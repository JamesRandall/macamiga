// The emulator core (Rust) as C: see ffi/src/lib.rs.
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/// An Amiga with its debugger and rewind. Use it from one thread at a time.
typedef struct AmigaSession AmigaSession;

#define AMIGA_THUMB_WIDTH 96
#define AMIGA_THUMB_HEIGHT 72

typedef struct {
    /// RGBA, `width` to a row: the whole of a line, blanking and all. Good until it next runs.
    const uint32_t *pixels;
    /// 912 (hires pixels) or 1824 (superhires).
    uint32_t width;
    /// Rows: two for every line. If it isn't interlaced only the even ones mean anything.
    uint32_t rows;
    bool interlaced;
    /// Where there's been a picture, in lores pixels and lines: left's more than right if nowhere.
    uint16_t left, right, top, bottom;
    uint64_t number;
} AmigaFrame;

/// From a description as JSON: `model`, `rom`, `hardDiscs`, and whatever's different from how it was sold.
/// NULL if it can't be made, with why in `error` (free it with amiga_string_free).
AmigaSession *amiga_new(const char *machine, char **error);
void amiga_free(AmigaSession *s);
void amiga_string_free(char *s);
void amiga_bytes_free(uint8_t *p, size_t length);

/// Runs for at most so many colour clocks: 0 it did, 1 a frame ended, 2 the debugger stopped it.
int32_t amiga_run(AmigaSession *s, uint64_t clocks);
uint64_t amiga_now(const AmigaSession *s);
/// Colour clocks a second.
double amiga_hz(const AmigaSession *s);
/// Frames a second, as things are.
double amiga_rate(const AmigaSession *s);
void amiga_frame(const AmigaSession *s, AmigaFrame *out);
/// Takes the sound made since last time: 48 kHz, left and right. Says how many numbers.
size_t amiga_audio(AmigaSession *s, float *out, size_t max);
/// The latest of each channel's sound, before it's mixed: 1024 samples each, four in all.
void amiga_scope(const AmigaSession *s, int8_t *out);

/// A key going down or up, by its Amiga code.
void amiga_key(AmigaSession *s, uint8_t code, bool down);
void amiga_mouse(AmigaSession *s, double dx, double dy);
/// Where the pointer should go: lores pixels and lines, in the whole frame.
void amiga_point(AmigaSession *s, double x, double y);
/// What's held on a port (0 or 1): up, down, left, right, fire (left button), 2 (right), 3 (middle), green, yellow, play, back, forward.
void amiga_port(AmigaSession *s, uint8_t port, uint16_t bits, uint8_t x, uint8_t y);
/// Bits: 0 power (the bright LED), 1 to 4 drive motors, 5 writing, 6 hard disc, 7 typing, 8 Caps Lock, 9 halted.
uint32_t amiga_lights(AmigaSession *s);
/// How often each drive's head has stepped.
void amiga_steps(const AmigaSession *s, uint32_t *out);
/// Bits for each drive whose disc has been written to and not saved; bit 4 if a hard disc has.
uint32_t amiga_unsaved(const AmigaSession *s);
/// How many characters have ever been printed.
uint64_t amiga_printed(const AmigaSession *s);
/// Who had each clock of each line of the last frame: 228 to a line. Says how many.
size_t amiga_owners(const AmigaSession *s, uint8_t *out, size_t max);

/// Everything else, as JSON: {"ok": …} or {"error": "…"}. With no session, the few that don't need one.
char *amiga_command(AmigaSession *s, const char *name, const char *arguments);
void amiga_peek(const AmigaSession *s, uint32_t address, uint8_t *out, size_t length);
bool amiga_poke(AmigaSession *s, uint32_t address, const uint8_t *data, size_t length);

uint8_t *amiga_save_state(AmigaSession *s, size_t *length);
/// NULL if it worked, or why not.
char *amiga_load_state(AmigaSession *s, const uint8_t *data, size_t length);

/// A rewind snapshot's picture, and when it was.
uint64_t amiga_thumbnail(const AmigaSession *s, size_t index, uint32_t *out);
char *amiga_screen_text(const AmigaSession *s);
