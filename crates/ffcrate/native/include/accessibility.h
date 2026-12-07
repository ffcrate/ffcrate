#ifndef FFCRATE_ACCESSIBILITY_H
#define FFCRATE_ACCESSIBILITY_H
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

void ffcrate_accessibility_read(void *host, uint64_t window, void *target,
    void (*receive)(void *, const uint8_t *, size_t));
bool ffcrate_accessibility_action(void *host, uint64_t window, uint64_t node,
    uint32_t action, const uint8_t *text, size_t length);

#endif
