#pragma once
#include <stddef.h>
void jx_run(const char *startup_error, int expanded);
const unsigned char *jx_asset(int kind, size_t *length);
int jx_demo(void);
int jx_public_profile(void);
int jx_locked(void);
int jx_needs_setup(void);
int jx_keychain(void);
int jx_allow_keychain(void);
int jx_zoom(void);
void jx_set_zoom(int value);
int jx_count(void);
int jx_mark(int row, int column);
const char *jx_name(int row);
const char *jx_code(int row, int next, int full);
int jx_auth(void);
// Strings are borrowed until the next call. Mutations return NULL on success.
const char *jx_unlock(const char *pin);
const char *jx_begin(const char *pin);
void jx_cancel(void);
int jx_rows(void);
const char *jx_field(int row, int col);
void jx_clear(void);
void jx_add(const char *name, const char *secret, const char *prefix, const char *suffix);
const char *jx_pin(const char *pin);
void jx_discard_pin(void);
const char *jx_save(int target_keychain);
const char *jx_transfer(int exporting, const char *path, const char *password);
const char *jx_qr(const char *path, const unsigned char *bytes, size_t len);
const char *jx_notice(void);
