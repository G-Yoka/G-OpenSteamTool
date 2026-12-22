// dwmapi.dll HiJack Project

#include <windows.h>
#include <cstring>

// 2026-12: Steam 11.34.72.15 made steamui.dll import DwmSetWindowAttribute from
// dwmapi.dll. A bare "DWMAPI.<name>" forwarder resolves through the normal search
// order to this proxy itself (dwmapi is not a KnownDLL), the export never
// resolves (error 193) and the loader aborts -> "Failed to load steamui.dll".
// Forward to the real system DLL by absolute path instead.
#define DWMAPI_REAL "C:\\Windows\\System32\\dwmapi."
#define EXPORT_NAMED(name, ord) __pragma(comment(linker, "/EXPORT:" #name "=" DWMAPI_REAL #name ",@" #ord))
#define EXPORT_NONAME(ord) __pragma(comment(linker, "/EXPORT:#" #ord "=" DWMAPI_REAL "#" #ord ",@" #ord ",NONAME"))



EXPORT_NAMED(DllCanUnloadNow, 111)
EXPORT_NAMED(DllGetClassObject, 115)
EXPORT_NAMED(DwmAttachMilContent, 116)
EXPORT_NAMED(DwmDefWindowProc, 117)
EXPORT_NAMED(DwmDetachMilContent, 118)
EXPORT_NAMED(DwmEnableBlurBehindWindow, 119)
EXPORT_NAMED(DwmEnableComposition, 102)
EXPORT_NAMED(DwmEnableMMCSS, 120)
EXPORT_NAMED(DwmExtendFrameIntoClientArea, 121)
EXPORT_NAMED(DwmFlush, 122)
EXPORT_NAMED(DwmGetColorizationColor, 123)
EXPORT_NAMED(DwmGetCompositionTimingInfo, 125)
EXPORT_NAMED(DwmGetGraphicsStreamClient, 126)
EXPORT_NAMED(DwmGetGraphicsStreamTransformHint, 129)
EXPORT_NAMED(DwmGetTransportAttributes, 130)
EXPORT_NAMED(DwmGetUnmetTabRequirements, 133)
EXPORT_NAMED(DwmGetWindowAttribute, 134)
EXPORT_NAMED(DwmInvalidateIconicBitmaps, 149)
EXPORT_NAMED(DwmIsCompositionEnabled, 188)
EXPORT_NAMED(DwmModifyPreviousDxFrameDuration, 189)
EXPORT_NAMED(DwmQueryThumbnailSourceSize, 190)
EXPORT_NAMED(DwmRegisterThumbnail, 191)
EXPORT_NAMED(DwmRenderGesture, 192)
EXPORT_NAMED(DwmSetDxFrameDuration, 193)
EXPORT_NAMED(DwmSetIconicLivePreviewBitmap, 194)
EXPORT_NAMED(DwmSetIconicThumbnail, 195)
EXPORT_NAMED(DwmSetPresentParameters, 196)
EXPORT_NAMED(DwmSetWindowAttribute, 197)
EXPORT_NAMED(DwmShowContact, 198)
EXPORT_NAMED(DwmTetherContact, 199)
EXPORT_NAMED(DwmTetherTextContact, 156)
EXPORT_NAMED(DwmTransitionOwnedWindow, 200)
EXPORT_NAMED(DwmUnregisterThumbnail, 201)
EXPORT_NAMED(DwmUpdateThumbnailProperties, 202)
EXPORT_NAMED(DwmpAllocateSecurityDescriptor, 136)
EXPORT_NAMED(DwmpDxGetWindowSharedSurface, 100)
EXPORT_NAMED(DwmpDxUpdateWindowSharedSurface, 101)
EXPORT_NAMED(DwmpDxgiIsThreadDesktopComposited, 128)
EXPORT_NAMED(DwmpEnableDDASupport, 143)
EXPORT_NAMED(DwmpFreeSecurityDescriptor, 137)
EXPORT_NAMED(DwmpGetColorizationParameters, 127)
EXPORT_NAMED(DwmpRenderFlick, 135)
EXPORT_NAMED(DwmpSetColorizationParameters, 131)
EXPORT_NAMED(DwmpUpdateProxyWindowForCapture, 183)
EXPORT_NONAME(103)
EXPORT_NONAME(104)
EXPORT_NONAME(105)
EXPORT_NONAME(106)
EXPORT_NONAME(107)
EXPORT_NONAME(108)
EXPORT_NONAME(109)
EXPORT_NONAME(110)
EXPORT_NONAME(112)
EXPORT_NONAME(113)
EXPORT_NONAME(114)
EXPORT_NONAME(124)
EXPORT_NONAME(132)
EXPORT_NONAME(138)
EXPORT_NONAME(139)
EXPORT_NONAME(140)
EXPORT_NONAME(141)
EXPORT_NONAME(142)
EXPORT_NONAME(144)
EXPORT_NONAME(145)
EXPORT_NONAME(146)
EXPORT_NONAME(147)
EXPORT_NONAME(148)
EXPORT_NONAME(150)
EXPORT_NONAME(151)
EXPORT_NONAME(152)
EXPORT_NONAME(153)
EXPORT_NONAME(154)
EXPORT_NONAME(155)
EXPORT_NONAME(157)
EXPORT_NONAME(158)
EXPORT_NONAME(159)
EXPORT_NONAME(160)
EXPORT_NONAME(161)
EXPORT_NONAME(162)
EXPORT_NONAME(163)
EXPORT_NONAME(164)
EXPORT_NONAME(165)
EXPORT_NONAME(166)
EXPORT_NONAME(167)
EXPORT_NONAME(168)
EXPORT_NONAME(169)
EXPORT_NONAME(170)
EXPORT_NONAME(171)
EXPORT_NONAME(172)
EXPORT_NONAME(173)
EXPORT_NONAME(174)
EXPORT_NONAME(175)
EXPORT_NONAME(176)
EXPORT_NONAME(177)
EXPORT_NONAME(178)
EXPORT_NONAME(179)
EXPORT_NONAME(180)
EXPORT_NONAME(181)
EXPORT_NONAME(182)
EXPORT_NONAME(184)
EXPORT_NONAME(185)
EXPORT_NONAME(186)
EXPORT_NONAME(187)

// Only inject when the host process is steam.exe (case-insensitive).
// LoadLibraryA itself guarantees that OpenSteamTool.dll's DllMain
// runs at most once per process, so multiple hijack DLLs can safely
// call this without additional synchronisation.
BOOL OpenSteamToolLoad()
{
    char exePath[MAX_PATH];
    if (GetModuleFileNameA(NULL, exePath, MAX_PATH))
    {
        const char* exeName = strrchr(exePath, '\\');
        exeName = exeName ? exeName + 1 : exePath;
        if (_stricmp(exeName, "steam.exe") != 0)
            return TRUE;   // not Steam — let the proxy load, but don't inject
    }
    return LoadLibraryA("OpenSteamTool.dll") != NULL;
}


BOOL APIENTRY DllMain(HMODULE hModule, DWORD dwReason, PVOID pvReserved)
{
    switch (dwReason)
    {
    case DLL_PROCESS_ATTACH:
        {
            DisableThreadLibraryCalls(hModule);
            if ( !OpenSteamToolLoad() )
                return FALSE;
            break;
        }
    case DLL_THREAD_ATTACH:
    case DLL_THREAD_DETACH:
    case DLL_PROCESS_DETACH:
        break;
    }
    return TRUE;
}
