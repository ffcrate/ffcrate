#pragma once
#include <stdint.h>

typedef struct {
    float scale, screen_width, screen_height;
    float top, right, bottom, left;
    int32_t rotation;
    float system_top, system_right, system_bottom, system_left;
    float visible_width, visible_height;
    float keyboard_inset; // Current overlap with the canvas, including during animation.
} FFViewport;
