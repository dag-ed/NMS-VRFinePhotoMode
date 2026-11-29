#pragma once
#include <cstdint>

// One update per SteamVR input snapshot, irrespective of how many consumers
// read the action that frame. A tap is a one-snapshot pulse on release.
struct PhotoButton {
    static constexpr std::uint64_t hold_ms = 550;
    bool down{}, fired{}, menu{}, changed{};
    bool interrupted{};
    std::uint64_t start{};

    void interrupt() {
        interrupted = true;
        down = fired = menu = changed = false;
    }

    bool update(bool pressed, std::uint64_t now) {
        if (interrupted) {
            interrupted = pressed;
            return false;
        }
        const bool previous_menu = menu;
        menu = false;
        bool photo = false;
        if (pressed && !down) {
            start = now;
            fired = false;
        } else if (down && !fired) {
            if (now - start >= hold_ms) {
                fired = true;
                photo = true;
            } else if (!pressed) {
                menu = true;
            }
        }
        down = pressed;
        changed = menu != previous_menu;
        return photo;
    }
};
