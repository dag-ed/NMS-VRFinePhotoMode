"""Read the optional API key without forwarding it to local workers."""

import ctypes
from ctypes import wintypes
import os


TARGET = "NMSVR-OpenAI-Benchmark"
API_KEY = "OPENAI_API_KEY"


class Credential(ctypes.Structure):
    _fields_ = [
        ("Flags", wintypes.DWORD),
        ("Type", wintypes.DWORD),
        ("TargetName", wintypes.LPWSTR),
        ("Comment", wintypes.LPWSTR),
        ("LastWritten", wintypes.FILETIME),
        ("CredentialBlobSize", wintypes.DWORD),
        ("CredentialBlob", ctypes.c_void_p),
        ("Persist", wintypes.DWORD),
        ("AttributeCount", wintypes.DWORD),
        ("Attributes", ctypes.c_void_p),
        ("TargetAlias", wintypes.LPWSTR),
        ("UserName", wintypes.LPWSTR),
    ]


def decode_key(blob):
    encoding = "utf-16-le" if b"\0" in blob else "ascii"
    try:
        return validate_key(blob.decode(encoding).rstrip("\0"))
    except UnicodeDecodeError:
        raise ValueError("the Windows credential does not contain a readable API key") from None


def validate_key(value):
    key = value.strip()
    if not key or not all(33 <= ord(character) <= 126 for character in key):
        raise ValueError("the configured API key has an invalid value")
    return key


def read_windows_credential():
    api = ctypes.WinDLL("advapi32", use_last_error=True)
    read = api.CredReadW
    read.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD,
                     ctypes.POINTER(ctypes.POINTER(Credential))]
    read.restype = wintypes.BOOL
    release = api.CredFree
    release.argtypes = [ctypes.c_void_p]
    release.restype = None
    result = ctypes.POINTER(Credential)()
    if not read(TARGET, 1, 0, ctypes.byref(result)):  # CRED_TYPE_GENERIC
        error = ctypes.get_last_error()
        if error == 1168:  # ERROR_NOT_FOUND
            return None
        raise ValueError(f"Windows Credential Manager read failed (Win32 error {error})")
    try:
        entry = result.contents
        blob = ctypes.string_at(entry.CredentialBlob, entry.CredentialBlobSize) if entry.CredentialBlob else b""
        return decode_key(blob)
    finally:
        release(result)


def configured_key():
    if key := os.environ.get(API_KEY, "").strip():
        return validate_key(key)
    if os.name == "nt" and (key := read_windows_credential()):
        return key
    raise ValueError(f"configure {API_KEY} or the Windows generic credential {TARGET}")


def worker_environment(environment=None):
    values = os.environ if environment is None else environment
    return {name: value for name, value in values.items() if name.upper() != API_KEY}
