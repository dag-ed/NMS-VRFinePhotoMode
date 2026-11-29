#include "photo_button.hpp"
#include <cassert>

int main() {
    PhotoButton button;
    assert(!button.update(true, 100) && !button.menu);
    assert(!button.update(false, 649) && button.menu && button.changed);
    assert(!button.update(false, 661) && !button.menu && button.changed);
    assert(!button.update(true, 700));
    assert(!button.update(true, 1249) && !button.menu);
    assert(button.update(true, 1250) && !button.menu);
    assert(!button.update(true, 1370));
    assert(!button.update(false, 1400) && !button.menu);
    assert(!button.update(true, 1500));
    assert(button.update(false, 2100) && !button.menu);
    assert(!button.update(true, 3000));
    button.interrupt();
    assert(!button.update(true, 4000) && button.interrupted && !button.menu);
    assert(!button.update(false, 4100) && !button.interrupted && !button.menu && !button.changed);
    assert(!button.update(true, 4200));
    assert(!button.update(false, 4300) && button.menu);
}
