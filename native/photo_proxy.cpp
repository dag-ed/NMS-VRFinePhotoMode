#include <windows.h>
#include <shellapi.h>
#include <xinput.h>

#include <filesystem>
#include <string>

namespace {

FARPROC system_xinput(const char* name) {
    static const HMODULE library = []() noexcept -> HMODULE {
        wchar_t path[MAX_PATH];
        const UINT count = GetSystemDirectoryW(path, ARRAYSIZE(path));
        constexpr wchar_t suffix[] = L"\\xinput9_1_0.dll";
        if (!count || count + ARRAYSIZE(suffix) > ARRAYSIZE(path)) return nullptr;
        wmemcpy(path + count, suffix, ARRAYSIZE(suffix));
        return LoadLibraryExW(path, nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
    }();
    return library ? GetProcAddress(library, name) : nullptr;
}

bool vr_requested() {
    int count = 0;
    auto arguments = CommandLineToArgvW(GetCommandLineW(), &count);
    if (!arguments) return false;
    bool vr = false;
    for (int i = 1; i < count && !vr; ++i) {
        vr = _wcsicmp(arguments[i], L"-hmdenable=1") == 0 ||
             (_wcsicmp(arguments[i], L"-hmdenable") == 0 && i + 1 < count && wcscmp(arguments[i + 1], L"1") == 0);
    }
    LocalFree(arguments);
    return vr;
}

DWORD WINAPI start_photo(void*) noexcept {
    try {
        wchar_t executable[32768];
        const DWORD length = GetModuleFileNameW(nullptr, executable, ARRAYSIZE(executable));
        if (!length || length == ARRAYSIZE(executable)) return 0;
        const std::filesystem::path game(executable);
        if (_wcsicmp(game.filename().c_str(), L"NMS.exe") != 0 || !vr_requested()) return 0;

        const auto package = game.parent_path() / L"NMSVR_FinePhotoMode_DLL";
        const auto python = package / L"runtime/python.exe";
        const auto script = package / L"dll_bootstrap.py";
        if (!std::filesystem::is_regular_file(package / L"dll-photo-size.txt") ||
            !std::filesystem::is_regular_file(python) || !std::filesystem::is_regular_file(script)) return 0;

        // Use the same startup grace period as the existing Steam wrapper.
        Sleep(15000);
        std::wstring command = L"\"" + python.wstring() + L"\" -u \"" + script.wstring() + L"\" " +
                               std::to_wstring(GetCurrentProcessId()) + L" \"" + game.wstring() + L"\"";
        STARTUPINFOW startup{};
        startup.cb = sizeof(startup);
        PROCESS_INFORMATION process{};
        if (CreateProcessW(python.c_str(), command.data(), nullptr, nullptr, FALSE, CREATE_NO_WINDOW,
                           nullptr, package.c_str(), &startup, &process)) {
            CloseHandle(process.hThread);
            CloseHandle(process.hProcess);
        } else {
            OutputDebugStringW(L"NMSVR Photo: could not start the bundled Python runtime.\n");
        }
    } catch (...) {
        OutputDebugStringW(L"NMSVR Photo: automatic initialization failed.\n");
    }
    return 0;
}

} // namespace

extern "C" DWORD WINAPI XInputGetState(DWORD user, XINPUT_STATE* state) noexcept {
    static const auto function = reinterpret_cast<decltype(&XInputGetState)>(system_xinput("XInputGetState"));
    return function ? function(user, state) : ERROR_DEVICE_NOT_CONNECTED;
}

extern "C" DWORD WINAPI XInputSetState(DWORD user, XINPUT_VIBRATION* vibration) noexcept {
    static const auto function = reinterpret_cast<decltype(&XInputSetState)>(system_xinput("XInputSetState"));
    return function ? function(user, vibration) : ERROR_DEVICE_NOT_CONNECTED;
}

extern "C" DWORD WINAPI XInputGetCapabilities(DWORD user, DWORD flags, XINPUT_CAPABILITIES* capabilities) noexcept {
    static const auto function = reinterpret_cast<decltype(&XInputGetCapabilities)>(system_xinput("XInputGetCapabilities"));
    return function ? function(user, flags, capabilities) : ERROR_DEVICE_NOT_CONNECTED;
}

extern "C" DWORD WINAPI XInputGetDSoundAudioDeviceGuids(DWORD user, GUID* render, GUID* capture) {
    static const auto function = reinterpret_cast<decltype(&XInputGetDSoundAudioDeviceGuids)>(
        system_xinput("XInputGetDSoundAudioDeviceGuids"));
    return function ? function(user, render, capture) : ERROR_DEVICE_NOT_CONNECTED;
}

BOOL WINAPI DllMain(HINSTANCE, DWORD reason, LPVOID) {
    if (reason == DLL_PROCESS_ATTACH) {
        // No waiting, I/O, or library loading under the Windows loader lock.
        if (const HANDLE thread = CreateThread(nullptr, 0, start_photo, nullptr, 0, nullptr)) CloseHandle(thread);
    }
    return TRUE;
}
