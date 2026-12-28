#include <flutter/dart_project.h>
#include <flutter/flutter_view_controller.h>
#include <windows.h>

#include <algorithm>

#include "flutter_window.h"
#include "utils.h"

namespace {

constexpr wchar_t kTitle[] = L"VasleshKon";
// Registered by win32_window.cpp. Every Flutter app uses this class name.
constexpr wchar_t kWindowClass[] = L"FLUTTER_RUNNER_WIN32_WINDOW";

// Client sizes in logical pixels.
constexpr SIZE kStartSize = {664, 416};
constexpr SIZE kMinimumSize = {360, 408};

// The custom frame occupies the client area, with no extra caption height.
SIZE WindowSize(HWND window, SIZE logical) {
  const UINT dpi = ::GetDpiForWindow(window);
  return {::MulDiv(logical.cx, dpi, 96), ::MulDiv(logical.cy, dpi, 96)};
}

class MainWindow : public FlutterWindow {
 public:
  using FlutterWindow::FlutterWindow;

 protected:
  LRESULT MessageHandler(HWND window, UINT const message, WPARAM const wparam,
                         LPARAM const lparam) noexcept override {
    if (message == WM_GETMINMAXINFO) {
      const SIZE minimum = WindowSize(window, kMinimumSize);
      reinterpret_cast<MINMAXINFO*>(lparam)->ptMinTrackSize = {minimum.cx,
                                                               minimum.cy};
      return 0;
    }
    return FlutterWindow::MessageHandler(window, message, wparam, lparam);
  }
};

// Centers the start size on the screen, shrunk if the screen is too small.
void PlaceWindow(HWND window) {
  MONITORINFO monitor = {sizeof(monitor)};
  ::GetMonitorInfo(::MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST),
                   &monitor);
  const RECT& work = monitor.rcWork;
  const SIZE size = WindowSize(window, kStartSize);
  const LONG width = std::min(size.cx, work.right - work.left);
  const LONG height = std::min(size.cy, work.bottom - work.top);
  ::SetWindowPos(window, nullptr,
                 work.left + (work.right - work.left - width) / 2,
                 work.top + (work.bottom - work.top - height) / 2, width, height,
                 SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
}

// Returns false, after raising the first window, if the app already runs in
// this session. The mutex is held until the process ends.
bool ClaimSingleInstance(bool advanced, bool exit_requested) {
  const HANDLE mutex =
      ::CreateMutexW(nullptr, FALSE, L"Local\\VasleshKon.SingleInstance");
  // Access is denied when the first instance runs elevated.
  const DWORD error = ::GetLastError();
  if (error != ERROR_ALREADY_EXISTS && (mutex || error != ERROR_ACCESS_DENIED)) {
    return true;
  }
  if (const HWND first = ::FindWindowW(kWindowClass, kTitle)) {
    ::ShowWindow(first, ::IsIconic(first) ? SW_RESTORE : SW_SHOW);
    ::SetForegroundWindow(first);
    if (exit_requested) {
      ::PostMessageW(first, WM_CLOSE, 0, 0);
    } else if (advanced) {
      ::PostMessageW(first, FlutterWindow::kAdvanced, 0, 0);
    }
  }
  return false;
}

}  // namespace

int APIENTRY wWinMain(_In_ HINSTANCE instance, _In_opt_ HINSTANCE prev,
                      _In_ wchar_t *command_line, _In_ int show_command) {
  // Attach to console when present (e.g., 'flutter run') or create a
  // new console when running with a debugger.
  if (!::AttachConsole(ATTACH_PARENT_PROCESS) && ::IsDebuggerPresent()) {
    CreateAndAttachConsole();
  }

  auto command_line_arguments = GetCommandLineArguments();
  const bool advanced = std::find(command_line_arguments.begin(),
                                  command_line_arguments.end(), "--advanced")
                        != command_line_arguments.end();
  const bool exit_requested = std::find(command_line_arguments.begin(),
                                        command_line_arguments.end(), "--exit")
                              != command_line_arguments.end();
  if (!ClaimSingleInstance(advanced, exit_requested)) {
    return EXIT_SUCCESS;
  }

  // Initialize COM, so that it is available for use in the library and/or
  // plugins.
  ::CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);

  flutter::DartProject project(L"data");

  project.set_dart_entrypoint_arguments(std::move(command_line_arguments));

  MainWindow window(project);
  Win32Window::Point origin(0, 0);
  Win32Window::Size size(kStartSize.cx, kStartSize.cy);
  if (!window.Create(kTitle, origin, size)) {
    return EXIT_FAILURE;
  }
  PlaceWindow(window.GetHandle());
  window.SetQuitOnClose(true);

  ::MSG msg;
  while (::GetMessage(&msg, nullptr, 0, 0)) {
    ::TranslateMessage(&msg);
    ::DispatchMessage(&msg);
  }

  ::CoUninitialize();
  return EXIT_SUCCESS;
}
