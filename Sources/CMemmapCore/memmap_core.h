// The C interface of the Rust core (core/src/ffi.rs). Data crosses as UTF-8 JSON.
// Strings returned here are released with mm_string_free; snapshots not given to
// mm_app_apply_snapshot with mm_snapshot_free.
#ifndef MEMMAP_CORE_H
#define MEMMAP_CORE_H

#include <stdbool.h>
#include <stdint.h>

typedef struct MmApp MmApp;
typedef struct MmSnapshot MmSnapshot;

uint32_t mm_abi_version(void);
char *mm_last_error(void);
void mm_string_free(char *text);

// Blocks while it reads every process. Call it off the main thread. Null on failure.
MmSnapshot *mm_collect(bool split, bool demo);
void mm_snapshot_free(MmSnapshot *snapshot);
char *mm_snapshot_json(const MmSnapshot *snapshot);

// The view state. Use one app from one thread at a time.
MmApp *mm_app_new(const char *settings_json);
void mm_app_free(MmApp *app);
uint32_t mm_app_apply_snapshot(MmApp *app, MmSnapshot *snapshot);
uint32_t mm_app_dispatch(MmApp *app, const char *action_json);
bool mm_app_wants_split(const MmApp *app);
char *mm_app_settings_json(const MmApp *app);
char *mm_app_scene_json(const MmApp *app);
char *mm_app_panel_json(const MmApp *app);

#endif
