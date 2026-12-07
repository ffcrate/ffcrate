#pragma once
#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>
#include "viewport.h"

typedef struct { const uint16_t *data; size_t len; } FFText;
typedef struct { float x, y; } FFPoint;
typedef struct { float width, height; } FFSize;
typedef struct { float x, y, width, height; } FFRect;
typedef struct { uint64_t player; FFRect frame, clip; } FFVideoPlacement;
typedef struct { float a, b, c, d, tx, ty; } FFAffine;
typedef struct { uint8_t r, g, b, a; } FFColor;
typedef struct { uint32_t kind, code, flags; float x, y, a, b; } FFEvent;

void ffcrate_host_event(void *, uint64_t, FFEvent, const uint8_t *, size_t);
void ffcrate_mobile_event_utf16(void *, uint64_t, FFEvent, FFText);
void ffcrate_host_paint(void *, uint64_t, void *, float, float, const FFViewport *);
bool ffcrate_host_uses_backdrop(void *, uint64_t);
FFColor ffcrate_host_canvas_color(void *, uint64_t);
void ffcrate_mobile_document_result(void *, uint64_t, uint64_t, FFText, bool);
uint32_t ffcrate_mobile_ime(void *, uint64_t);
void ffcrate_blur_bgra(uint8_t *, size_t, size_t, FFRect, FFRect, float, float, FFColor, bool);
bool ffcrate_background_start(FFText, uint64_t, void (*)(uint64_t, bool));
void ffcrate_background_cancel(uint64_t);

void ff_mobile_window(uint64_t, uint32_t, FFText, bool);
bool ff_mobile_browser(FFText);
bool ff_mobile_reduced_motion(void);
uint8_t ff_mobile_orientation(void);
bool ff_mobile_font(FFText);
uint64_t ff_mobile_copy(FFText);
uint64_t ff_mobile_clipboard_stamp(void);
void ff_mobile_paste(uint64_t, bool);
bool ff_mobile_choose(uint64_t, uint64_t, FFText, const FFText *, size_t, bool);
bool ff_mobile_export(uint64_t, uint64_t, const FFText *, size_t);
void ff_mobile_fill(void *, FFRect, FFColor, float, bool);
void ff_mobile_text(void *, FFPoint, FFText, FFText, float, uint32_t, FFColor, FFRect);
float ff_mobile_measure(void *, FFText, FFText, float, uint32_t);
FFSize ff_mobile_image_size(FFText);
void ff_mobile_image(void *, FFRect, FFText, uint32_t, FFRect, float);
void ff_mobile_clip(void *, FFRect, float);
void ff_mobile_scale(void *, FFPoint, float, float);
void ff_mobile_transform(void *, FFAffine);
void ff_mobile_restore(void *);
void ff_mobile_stroke(void *, const FFPoint *, size_t, float, FFColor);
void ff_mobile_blur(void *, FFRect, float, float, FFColor);
