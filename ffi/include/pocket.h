// The emulator core (Rust) as C: see ffi/src/lib.rs.
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/// A console with a cartridge in, its debugger and rewind. Use it from one thread at a time.
typedef struct PocketSession PocketSession;

#define POCKET_SOUND_RATE 48000
#define POCKET_THUMB_WIDTH 80
#define POCKET_THUMB_HEIGHT 76

/// From JSON: {"path": a ROM or a program's source, "model": "colour" or "grey", "language": "english" or "japanese",
/// "theme": the colours for grey games, 0 to 4, "time": what time it is there, in seconds since 1970, "bios": a file, for a console's own}.
/// Only the path has to be there.
/// NULL if it can't, with why in `error` (free it with pocket_string_free).
PocketSession *pocket_new(const char *description, char **error);
void pocket_free(PocketSession *s);
void pocket_string_free(char *s);
void pocket_bytes_free(uint8_t *p, size_t length);

/// Runs for at most `clocks`: 0 it did, 1 a frame ended, 2 the debugger stopped it.
int32_t pocket_run(PocketSession *s, uint64_t clocks);
uint64_t pocket_now(const PocketSession *s);
/// Its clocks, a second.
double pocket_hz(const PocketSession *s);
double pocket_refresh_rate(const PocketSession *s);
/// Whether the console's switched itself off.
bool pocket_crashed(const PocketSession *s);
/// The last whole frame, RGBA, until it next runs: 160 across and 152 down.
const uint32_t *pocket_frame(const PocketSession *s, uint32_t *width, uint32_t *height, uint64_t *number);
/// Video memory as a picture, RGBA: "tiles", "map", "sprites", "sprite", "palette" or "screen". Free it with pocket_bytes_free. NULL if there isn't one.
uint8_t *pocket_picture(const PocketSession *s, const char *what, const char *arguments, uint32_t *width, uint32_t *height, size_t *length);
/// Takes the sound made since last time: 48 kHz, left and right. Says how many numbers.
size_t pocket_audio(PocketSession *s, int16_t *out, size_t max);

/// What's held down, a bit each from the bottom: up, down, left, right, A, B, Option.
void pocket_input(PocketSession *s, uint8_t buttons);

/// Everything else, as JSON: {"ok": …} or {"error": "…"}. With no session, the few that don't need one.
char *pocket_command(PocketSession *s, const char *name, const char *arguments);
void pocket_peek(const PocketSession *s, uint32_t address, uint8_t *out, size_t length);
bool pocket_poke(PocketSession *s, uint32_t address, const uint8_t *data, size_t length);

/// Free it with pocket_bytes_free.
uint8_t *pocket_save_state(PocketSession *s, size_t *length);
/// NULL if it worked, or why it didn't.
char *pocket_load_state(PocketSession *s, const uint8_t *data, size_t length);

/// What's been saved on the cartridge: nothing (and no length) if nothing has. Free it with pocket_bytes_free.
uint8_t *pocket_ram(const PocketSession *s, size_t *length);
/// Goes up when there's something new to keep.
uint64_t pocket_ram_changes(const PocketSession *s);
bool pocket_load_ram(PocketSession *s, const uint8_t *data, size_t length);

/// A small picture of a moment there is to go back to, and when it was.
uint64_t pocket_thumbnail(const PocketSession *s, size_t index, uint32_t *out);
