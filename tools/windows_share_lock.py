"""Real Windows read handle that permits reads/writes while denying rename/delete."""
import ctypes
from ctypes import wintypes
import os

class DenyRename:
    def __init__(self,path):
        assert os.name=='nt','Windows sharing probe only'
        self.kernel=ctypes.WinDLL('kernel32',use_last_error=True)
        self.kernel.CreateFileW.argtypes=[wintypes.LPCWSTR,wintypes.DWORD,wintypes.DWORD,wintypes.LPVOID,wintypes.DWORD,wintypes.DWORD,wintypes.HANDLE]
        self.kernel.CreateFileW.restype=wintypes.HANDLE
        self.kernel.CloseHandle.argtypes=[wintypes.HANDLE]
        self.kernel.CloseHandle.restype=wintypes.BOOL
        self.handle=self.kernel.CreateFileW(str(path),0x80000000,1|2,None,3,0x80,None)
        if self.handle==ctypes.c_void_p(-1).value:raise ctypes.WinError(ctypes.get_last_error())
    def close(self):
        if self.handle is not None:
            assert self.kernel.CloseHandle(self.handle),ctypes.get_last_error()
            self.handle=None
    def __enter__(self):return self
    def __exit__(self,*args):self.close()

class ReadOnly:
    def __init__(self,path):
        assert os.name=='nt'
        self.path=str(path);self.kernel=ctypes.WinDLL('kernel32',use_last_error=True)
        self.kernel.GetFileAttributesW.argtypes=[wintypes.LPCWSTR];self.kernel.GetFileAttributesW.restype=wintypes.DWORD
        self.kernel.SetFileAttributesW.argtypes=[wintypes.LPCWSTR,wintypes.DWORD];self.kernel.SetFileAttributesW.restype=wintypes.BOOL
        self.previous=self.kernel.GetFileAttributesW(self.path);assert self.previous!=0xffffffff
        assert self.kernel.SetFileAttributesW(self.path,self.previous|1)
    def readonly(self):return bool(self.kernel.GetFileAttributesW(self.path)&1)
    def __enter__(self):return self
    def __exit__(self,*args):assert self.kernel.SetFileAttributesW(self.path,self.previous)
