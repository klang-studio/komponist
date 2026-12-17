//! Control-thread device selection and preparation shared by WAV export and Flatten.

use std::sync::Arc;
use std::time::Duration;

use komponist_bridge_protocol::RenderMode;
use komponist_engine::export::{ExportError, TrackExport};
use komponist_model::{Device, DeviceId, Project, TrackId};
use komponist_plugin_contract::device_assets::{
    AssetKind, AssetStatus, OfflineRequest, OfflineStatus,
};
use komponist_plugin_manager::DeviceStatus;

use crate::Session;
use crate::device_host::DeviceHost;

/// Time allowed for devices to reactivate and acknowledge the request at the render rate.
pub const READY_TIMEOUT: Duration = Duration::from_secs(5);

/// The isolated render scope tied to the document snapshot from which it was built.
#[derive(Clone)]
pub struct TrackRender {
    project: Arc<Project>,
    scope: Arc<TrackExport>,
}

impl TrackRender {
    /// The track, sidechain sources and time range that the worker will render.
    pub fn scope(&self) -> &TrackExport {
        &self.scope
    }

    pub(crate) fn matches(&self, project: &Arc<Project>) -> bool {
        Arc::ptr_eq(&self.project, project)
    }

    pub(crate) fn into_scope(self) -> Arc<TrackExport> {
        self.scope
    }
}

/// An active device that is still loading or unavailable for the render.
pub struct RenderDevice {
    pub id: DeviceId,
    pub track: Option<TrackId>,
    pub status: DeviceStatus,
}

/// A linked audio sample the device cannot play.
pub struct RenderAssetIssue {
    pub device: DeviceId,
    pub slot: u32,
    pub file: String,
}

impl Session {
    /// Builds a track render from the current document snapshot.
    pub fn track_render(&self, track: TrackId) -> Result<TrackRender, ExportError> {
        let project = Arc::clone(self.document().project());
        let scope = Arc::new(TrackExport::new(&project, track)?);
        Ok(TrackRender { project, scope })
    }

    /// Reports unavailable devices for WAV export, in document order.
    pub fn render_devices_not_ready(&self) -> Vec<RenderDevice> {
        let project = self.document().project();
        let host = self.engine().host();
        active_devices(project, None)
            .filter_map(|(track, device)| {
                let status = render_status(host, device.id, Some(device));
                (status != DeviceStatus::Ok).then_some(RenderDevice {
                    id: device.id,
                    track,
                    status,
                })
            })
            .collect()
    }

    /// Reports the first failed device for a track, or its first still-loading device.
    pub fn track_render_blocker(&self, track: &TrackRender) -> Option<(DeviceId, DeviceStatus)> {
        track_blocker(
            self.engine().host(),
            self.document().project(),
            track.scope(),
        )
    }

    /// Reports the first unavailable linked sample in render order.
    pub fn render_asset_issue(&self, track: Option<&TrackRender>) -> Option<RenderAssetIssue> {
        first_asset_issue(
            self.engine().host(),
            self.document().project(),
            track.map(TrackRender::scope),
        )
    }

    /// Reports an unavailable linked sample on a specific device.
    pub fn render_device_asset_issue(&self, id: DeviceId) -> Option<RenderAssetIssue> {
        asset_issue(self.engine().host(), self.document().project(), id)
    }
}

fn active_devices<'a>(
    project: &'a Project,
    track: Option<&'a TrackExport>,
) -> impl Iterator<Item = (Option<TrackId>, &'a Device)> {
    let source = track.map_or(project, TrackExport::project);
    source
        .tracks
        .iter()
        .map(|track| (Some(track.id), &track.channel.devices))
        .chain(std::iter::once((None, &source.master.devices)))
        .flat_map(|(track, chain)| chain.iter().map(move |device| (track, device.as_ref())))
        .filter(|(_, device)| !device.bypass)
}

fn render_status(host: &dyn DeviceHost, id: DeviceId, device: Option<&Device>) -> DeviceStatus {
    match host.status(id) {
        DeviceStatus::Ok if device.is_some_and(|device| host.render_assets_pending(device)) => {
            DeviceStatus::Loading
        }
        status => status,
    }
}

fn track_blocker(
    host: &dyn DeviceHost,
    project: &Project,
    track: &TrackExport,
) -> Option<(DeviceId, DeviceStatus)> {
    track
        .devices()
        .map(|id| {
            let device = project
                .find_device(id)
                .map(|(_, _, device)| device.as_ref());
            (id, render_status(host, id, device))
        })
        .filter(|(_, status)| *status != DeviceStatus::Ok)
        .min_by_key(|(_, status)| *status == DeviceStatus::Loading)
}

fn asset_issue(host: &dyn DeviceHost, project: &Project, id: DeviceId) -> Option<RenderAssetIssue> {
    let (_, _, device) = project.find_device(id)?;
    let (slot, link) = host
        .asset_slots(id)?
        .slots
        .iter()
        .filter(|slot| {
            slot.kind == AssetKind::AudioSample
                && matches!(slot.status, AssetStatus::Missing | AssetStatus::Failed(_))
        })
        .find_map(|slot| device.asset_links.get(&slot.id).map(|link| (slot, link)))?;
    Some(RenderAssetIssue {
        device: id,
        slot: slot.id,
        file: link
            .name()
            .map_or_else(|| slot.label.clone(), std::borrow::Cow::into_owned),
    })
}

fn first_asset_issue(
    host: &dyn DeviceHost,
    project: &Project,
    track: Option<&TrackExport>,
) -> Option<RenderAssetIssue> {
    active_devices(project, track).find_map(|(_, device)| asset_issue(host, project, device.id))
}

pub(super) struct OfflinePreparation {
    track: Option<Arc<TrackExport>>,
    devices: Vec<DeviceId>,
    explicit: Vec<DeviceId>,
    request: OfflineRequest,
    submitted: usize,
}

impl OfflinePreparation {
    pub(super) fn new(
        host: &dyn DeviceHost,
        project: &Project,
        track: Option<Arc<TrackExport>>,
        request: OfflineRequest,
    ) -> Self {
        let devices: Vec<_> = active_devices(project, track.as_deref())
            .map(|(_, device)| device.id)
            .collect();
        let mut preparation = Self {
            track,
            devices,
            explicit: Vec::new(),
            request,
            submitted: 0,
        };
        preparation.discover_ready_devices(host);
        preparation
    }

    fn discover_ready_devices(&mut self, host: &dyn DeviceHost) {
        for &id in &self.devices {
            if !self.explicit.contains(&id)
                && host.status(id) == DeviceStatus::Ok
                && host.supports_offline_preparation(id)
            {
                self.explicit.push(id);
            }
        }
    }

    pub(super) fn set_mode(&self, host: &mut dyn DeviceHost, mode: RenderMode) {
        if self.track.is_some() {
            host.set_selected_render_mode(&self.devices, mode);
        } else {
            host.set_render_mode(mode);
        }
    }

    pub(super) fn finish(&self, host: &mut dyn DeviceHost) {
        for &id in &self.explicit[..self.submitted] {
            host.set_offline_preparation(id, None);
        }
        self.set_mode(host, RenderMode::Realtime);
    }

    pub(super) fn ready(
        &mut self,
        host: &mut dyn DeviceHost,
        project: &Project,
        timed_out: bool,
    ) -> Option<Result<(), ExportError>> {
        for &id in &self.explicit {
            match host.status(id) {
                DeviceStatus::Ok => {}
                DeviceStatus::Loading if !timed_out => return None,
                _ => return Some(Err(ExportError::DeviceFailed(id))),
            }
        }
        // Devices that were unavailable at launch can join the render after reactivation.
        self.discover_ready_devices(host);
        for &id in &self.explicit[self.submitted..] {
            // Cleanup also covers the request if the host unwinds while posting it.
            self.submitted += 1;
            host.set_offline_preparation(id, Some(self.request));
        }
        for &id in &self.explicit {
            match host.offline_preparation_status(id) {
                Some(OfflineStatus::Ready) => {}
                Some(OfflineStatus::Failed) => return Some(Err(ExportError::DeviceFailed(id))),
                _ if !timed_out => return None,
                _ => return Some(Err(ExportError::DeviceFailed(id))),
            }
        }

        if let Some(track) = &self.track
            && let Some((id, status)) = track_blocker(host, project, track)
        {
            return if status == DeviceStatus::Loading && !timed_out {
                None
            } else {
                Some(Err(ExportError::DeviceFailed(id)))
            };
        }
        if let Some(issue) = first_asset_issue(host, project, self.track.as_deref()) {
            return Some(Err(ExportError::DeviceFailed(issue.device)));
        }
        if self.track.is_none()
            && !timed_out
            && active_devices(project, None).any(|(_, device)| {
                render_status(host, device.id, Some(device)) == DeviceStatus::Loading
            })
        {
            return None;
        }
        Some(Ok(()))
    }

    pub(super) fn validate_track(
        &self,
        host: &dyn DeviceHost,
        project: &Project,
        cancelled: bool,
    ) -> Result<(), ExportError> {
        let Some(track) = &self.track else {
            return Ok(());
        };
        if cancelled {
            return Err(ExportError::Cancelled);
        }
        if let Some((id, _)) = track_blocker(host, project, track) {
            return Err(ExportError::DeviceFailed(id));
        }
        Ok(())
    }
}
