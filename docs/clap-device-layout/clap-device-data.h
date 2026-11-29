#ifndef KOMPONIST_CLAP_DEVICE_DATA_H
#define KOMPONIST_CLAP_DEVICE_DATA_H

#include <stdint.h>
#include <clap/plugin.h>

#ifdef __cplusplus
extern "C" {
#endif

#define KOMPONIST_CLAP_EXT_DEVICE_DATA "org.klang-studio.komponist.device-data"
#define KOMPONIST_CLAP_DEVICE_DATA_MAX_ARRAYS UINT32_C(16)
#define KOMPONIST_CLAP_DEVICE_DATA_MAX_VALUES UINT32_C(256)
#define KOMPONIST_CLAP_DEVICE_DATA_MAX_TOTAL_VALUES UINT32_C(1024)
#define KOMPONIST_CLAP_DEVICE_DATA_MAX_SNAPSHOT_BYTES UINT32_C(4096)
#define KOMPONIST_CLAP_DEVICE_DATA_MAX_EDIT_BYTES UINT32_C(1024)
#define KOMPONIST_CLAP_DEVICE_DATA_EDIT_INVALID UINT32_C(0)
#define KOMPONIST_CLAP_DEVICE_DATA_EDIT_APPLIED UINT32_C(1)
#define KOMPONIST_CLAP_DEVICE_DATA_EDIT_UNCHANGED UINT32_C(2)
#define KOMPONIST_CLAP_DEVICE_DATA_EDIT_STALE UINT32_C(3)
#define KOMPONIST_CLAP_DEVICE_DATA_EDIT_UNAVAILABLE UINT32_C(4)

typedef struct komponist_clap_device_data {
    /* [main-thread] Writes one complete postcard snapshot. Returns bytes written, or 0 when
     * there is no snapshot or it does not fit. May run while audio is processing. */
    uint32_t (CLAP_ABI *snapshot)(const clap_plugin_t *plugin,
                                  uint8_t *destination,
                                  uint32_t capacity);

    /* [main-thread] Applies one bounded postcard edit. Returns a
     * KOMPONIST_CLAP_DEVICE_DATA_EDIT_* status. May run while audio is processing. */
    uint32_t (CLAP_ABI *edit)(const clap_plugin_t *plugin,
                              const uint8_t *source,
                              uint32_t length);
} komponist_clap_device_data_t;

#ifdef __cplusplus
}
#endif

#endif /* KOMPONIST_CLAP_DEVICE_DATA_H */
