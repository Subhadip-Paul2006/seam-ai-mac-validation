// Windows 10 1903+; build with the MSVC Windows SDK and C++/WinRT.
#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <d3d11.h>
#include <dxgi.h>
#include <cwchar>
#include <windows.graphics.capture.interop.h>
#include <windows.graphics.directx.direct3d11.interop.h>
#include <winrt/Windows.Foundation.h>
#include <winrt/Windows.Graphics.Capture.h>
#include <winrt/Windows.Graphics.DirectX.Direct3D11.h>
#include "window.h"

namespace Wgc = winrt::Windows::Graphics::Capture;
namespace WgcDx = winrt::Windows::Graphics::DirectX;
using SurfaceAccess = ::Windows::Graphics::DirectX::Direct3D11::IDirect3DDxgiInterfaceAccess;

SeamWindow seam_selected_window() {
    HWND window = GetForegroundWindow();
    DWORD pid = 0;
    if (!window || !GetWindowThreadProcessId(window, &pid) || !pid ||
        pid == GetCurrentProcessId() || !IsWindowVisible(window) || IsIconic(window)) {
        return {0, 0, SEAM_UNAVAILABLE};
    }
    // Windows can also redact or refuse the content in WGC itself.
    DWORD affinity = WDA_NONE;
    if (GetWindowDisplayAffinity(window, &affinity) && affinity != WDA_NONE) {
        return {0, 0, SEAM_DENIED};
    }
    return {reinterpret_cast<uintptr_t>(window), pid, SEAM_OK};
}

// Return only a category bit for the already-selected owner. No process
// enumeration, recording, UI data, or executable path crosses this boundary.
extern "C" int32_t seam_source_is_vscode(const SeamWindow *target) {
    if (!target || target->status != SEAM_OK || !target->owner || !target->window) return 0;
    DWORD owner = 0;
    HWND window = reinterpret_cast<HWND>(static_cast<uintptr_t>(target->window));
    if (!GetWindowThreadProcessId(window, &owner) || owner != target->owner) return 0;
    HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, owner);
    if (!process) return 0;
    wchar_t path[1024] = {};
    DWORD count = static_cast<DWORD>(sizeof(path) / sizeof(path[0]));
    const BOOL ok = QueryFullProcessImageNameW(process, 0, path, &count);
    CloseHandle(process);
    if (!ok) return 0;
    const wchar_t *name = std::wcsrchr(path, L'\\');
    return name && (!_wcsicmp(name + 1, L"Code.exe") || !_wcsicmp(name + 1, L"Code - Insiders.exe"));
}

namespace {
struct Apartment {
    Apartment() { winrt::init_apartment(winrt::apartment_type::multi_threaded); }
    ~Apartment() { winrt::uninit_apartment(); }
};

struct Capture {
    Wgc::Direct3D11CaptureFramePool pool{nullptr};
    Wgc::GraphicsCaptureSession session{nullptr};
    ~Capture() {
        // Even if StartCapture or reading the frame failed.
        try { if (session) session.Close(); } catch (...) {}
        try { if (pool) pool.Close(); } catch (...) {}
    }
};

int32_t validate(SeamWindow target, SeamRequest request) {
    if (request.cancelled(request.context)) return SEAM_CANCELLED;
    const auto current = seam_selected_window();
    if (current.status != SEAM_OK) return current.status;
    if (target.window != current.window || target.owner != current.owner) return SEAM_UNAVAILABLE;
    return SEAM_OK;
}

int32_t capture(SeamWindow target, SeamRequest request) {
    const auto deadline = GetTickCount64() + 2500;
    if (auto result = validate(target, request)) return result;
    Apartment apartment;
    if (!Wgc::GraphicsCaptureSession::IsSupported()) return SEAM_UNSUPPORTED;

    // Bind exactly the HWND selected by focusing it and pressing the shortcut.
    // Never use the desktop, a screen rectangle or an alternative HWND.
    auto factory = winrt::get_activation_factory<Wgc::GraphicsCaptureItem, IGraphicsCaptureItemInterop>();
    Wgc::GraphicsCaptureItem item{nullptr};
    winrt::check_hresult(factory->CreateForWindow(
        reinterpret_cast<HWND>(static_cast<uintptr_t>(target.window)),
        winrt::guid_of<Wgc::GraphicsCaptureItem>(), winrt::put_abi(item)));
    auto size = item.Size(); // Native pixels, even across monitors with different DPI.
    if (size.Width <= 0 || size.Height <= 0 || !seam_valid_size(size.Width, size.Height))
        return SEAM_UNAVAILABLE;

    winrt::com_ptr<ID3D11Device> device;
    winrt::com_ptr<ID3D11DeviceContext> context;
    winrt::check_hresult(D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr,
        D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0, D3D11_SDK_VERSION,
        device.put(), nullptr, context.put()));
    winrt::com_ptr<IInspectable> inspectable;
    winrt::check_hresult(CreateDirect3D11DeviceFromDXGIDevice(
        device.as<IDXGIDevice>().get(), inspectable.put()));
    auto runtimeDevice = inspectable.as<WgcDx::Direct3D11::IDirect3DDevice>();

    Capture stream;
    stream.pool = Wgc::Direct3D11CaptureFramePool::CreateFreeThreaded(
        runtimeDevice, WgcDx::DirectXPixelFormat::B8G8R8A8UIntNormalized, 1, size);
    stream.session = stream.pool.CreateCaptureSession(item);
    if (auto result = validate(target, request)) return result;
    stream.session.StartCapture(); // Leave Windows' recording indicator enabled.
    Wgc::Direct3D11CaptureFrame frame{nullptr};
    while (!frame) {
        if (auto result = validate(target, request)) return result;
        if (GetTickCount64() >= deadline) return SEAM_UNAVAILABLE;
        frame = stream.pool.TryGetNextFrame();
        if (!frame) Sleep(4);
    }

    auto content = frame.ContentSize();
    if (content.Width != size.Width || content.Height != size.Height)
        return SEAM_UNAVAILABLE; // A resize mid-frame can leave clipped/undefined pixels.

    auto access = frame.Surface().as<SurfaceAccess>();
    winrt::com_ptr<ID3D11Texture2D> source;
    winrt::check_hresult(access->GetInterface(__uuidof(ID3D11Texture2D), source.put_void()));
    D3D11_TEXTURE2D_DESC desc{};
    source->GetDesc(&desc);
    if (desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM ||
        desc.Width != static_cast<UINT>(content.Width) ||
        desc.Height != static_cast<UINT>(content.Height) ||
        desc.SampleDesc.Count != 1 || desc.MipLevels != 1 || desc.ArraySize != 1)
        return SEAM_UNAVAILABLE;

    desc.Usage = D3D11_USAGE_STAGING;
    desc.BindFlags = desc.MiscFlags = 0;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
    winrt::com_ptr<ID3D11Texture2D> staging;
    winrt::check_hresult(device->CreateTexture2D(&desc, nullptr, staging.put()));
    context->CopyResource(staging.get(), source.get());
    context->Flush();
    frame.Close();
    stream.session.Close();
    stream.session = nullptr;
    stream.pool.Close();
    stream.pool = nullptr;

    D3D11_MAPPED_SUBRESOURCE map{};
    for (;;) {
        if (auto result = validate(target, request)) return result;
        if (GetTickCount64() >= deadline) return SEAM_UNAVAILABLE;
        auto status = context->Map(staging.get(), 0, D3D11_MAP_READ,
                                   D3D11_MAP_FLAG_DO_NOT_WAIT, &map);
        if (status == DXGI_ERROR_WAS_STILL_DRAWING) { Sleep(2); continue; }
        winrt::check_hresult(status);
        break;
    }
    const auto result = request.pixels(request.context,
        static_cast<const uint8_t *>(map.pData), desc.Width, desc.Height, map.RowPitch);
    context->Unmap(staging.get(), 0);
    return result;
}
} // namespace

int32_t seam_capture_window(SeamWindow target, SeamRequest request) {
    try {
        if (target.status != SEAM_OK) return target.status;
        return capture(target, request);
    } catch (const winrt::hresult_error &error) {
        HRESULT hr = error.code();
        if (hr == E_ACCESSDENIED || hr == HRESULT_FROM_WIN32(ERROR_ACCESS_DISABLED_BY_POLICY))
            return SEAM_DENIED;
        if (hr == E_NOINTERFACE || hr == REGDB_E_CLASSNOTREG || hr == E_NOTIMPL ||
            hr == DXGI_ERROR_UNSUPPORTED)
            return SEAM_UNSUPPORTED;
        if (hr == E_ABORT || hr == HRESULT_FROM_WIN32(ERROR_CANCELLED))
            return SEAM_CANCELLED;
        if (hr == RO_E_CLOSED || hr == E_INVALIDARG ||
            hr == HRESULT_FROM_WIN32(ERROR_INVALID_WINDOW_HANDLE))
            return SEAM_UNAVAILABLE;
        return SEAM_FAILED;
    } catch (...) {
        return SEAM_FAILED;
    }
}
