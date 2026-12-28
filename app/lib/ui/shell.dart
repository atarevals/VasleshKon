import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'theme.dart';

enum AppPage { status, diagnostics, log, settings, help, details }

const _tabs = [
  (AppPage.settings, 'Settings', Icons.tune_rounded),
  (AppPage.diagnostics, 'Connection test', Icons.speed_rounded),
  (AppPage.details, 'Details', Icons.hub_outlined),
  (AppPage.log, 'Log', Icons.receipt_long_outlined),
  (AppPage.help, 'Help', Icons.help_outline),
];

class AppShell extends StatefulWidget {
  const AppShell({
    super.key,
    required this.pages,
    this.onOpened,
    this.advanced = false,
  });

  /// One page per destination, in navigation order.
  final List<Widget> pages;
  final bool advanced;
  final void Function(AppPage page)? onOpened;

  @override
  State<AppShell> createState() => AppShellState();
}

class AppShellState extends State<AppShell>
    with SingleTickerProviderStateMixin {
  late final _arrival = AnimationController(
    vsync: this,
    value: 1,
    duration: const Duration(milliseconds: 260),
  );
  final _contentKey = GlobalKey();
  late int _page = widget.advanced
      ? AppPage.settings.index
      : AppPage.status.index;
  static const _window = MethodChannel('vasleshkon/window');
  static const _navigation = MethodChannel('vasleshkon/navigation');

  AppPage get page => AppPage.values[_page];

  /// Shows [page] without reporting it as opened by the user.
  void show(AppPage page) {
    if (page.index == _page) return;
    setState(() => _page = page.index);
    if (!MediaQuery.disableAnimationsOf(context)) _arrival.forward(from: 0);
  }

  @override
  void initState() {
    super.initState();
    _navigation.setMethodCallHandler((call) async {
      if (mounted && call.method == 'advanced') _advanced();
    });
    HardwareKeyboard.instance.addHandler(_shortcut);
    FocusManager.instance.addListener(_keepFocusInView);
  }

  @override
  void dispose() {
    HardwareKeyboard.instance.removeHandler(_shortcut);
    FocusManager.instance.removeListener(_keepFocusInView);
    _navigation.setMethodCallHandler(null);
    _arrival.dispose();
    super.dispose();
  }

  // Flutter does not scroll back up when Tab wraps to the top of a page.
  void _keepFocusInView() {
    final focus = FocusManager.instance;
    final context = focus.primaryFocus?.context;
    if (context == null || focus.highlightMode == FocusHighlightMode.touch) {
      return;
    }
    // The start goes last, so it wins for a control taller than the page.
    for (final policy in [
      ScrollPositionAlignmentPolicy.keepVisibleAtEnd,
      ScrollPositionAlignmentPolicy.keepVisibleAtStart,
    ]) {
      Scrollable.ensureVisible(context, alignmentPolicy: policy);
    }
  }

  void _select(int page) {
    show(AppPage.values[page]);
    widget.onOpened?.call(AppPage.values[page]);
  }

  bool _shortcut(KeyEvent event) {
    if (event is! KeyDownEvent || ModalRoute.of(context)?.isCurrent != true) {
      return false;
    }
    if (event.logicalKey == LogicalKeyboardKey.escape &&
        page != AppPage.status) {
      _select(0);
      return true;
    }
    if (event.logicalKey == LogicalKeyboardKey.comma &&
        HardwareKeyboard.instance.isControlPressed) {
      _advanced();
      return true;
    }
    return false;
  }

  void _advanced() => _select(AppPage.settings.index);

  Future<void> _menu(Offset position) async {
    final bounds = Offset.zero & MediaQuery.sizeOf(context);
    final open = await showMenu<bool>(
      context: context,
      position: RelativeRect.fromRect(position & const Size(1, 1), bounds),
      color: context.panel,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(14),
        side: BorderSide(color: context.line),
      ),
      items: const [
        PopupMenuItem(
          value: true,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Icon(Icons.tune_rounded, size: 19),
              SizedBox(width: 12),
              Flexible(child: Text('Advanced settings')),
            ],
          ),
        ),
      ],
    );
    if (mounted && open == true) _advanced();
  }

  @override
  Widget build(BuildContext context) {
    final home = page == AppPage.status;
    final appearance = Appearance.of(context);
    final narrow =
        MediaQuery.sizeOf(context).width < 560 ||
        MediaQuery.textScalerOf(context).scale(10) > 12;
    return Scaffold(
      body: SafeArea(
        child: Column(
          children: [
            GestureDetector(
              behavior: HitTestBehavior.opaque,
              onSecondaryTapUp: (details) => _menu(details.globalPosition),
              child: SizedBox(
                height: 56,
                child: Row(
                  children: [
                    const SizedBox(width: 14),
                    if (home)
                      _BarButton(
                        key: const ValueKey('brand'),
                        label: 'Advanced settings',
                        onPressed: _advanced,
                        child: const LogoMark(size: 27),
                      )
                    else
                      _BarButton(
                        label: 'Back to home',
                        onPressed: () => _select(0),
                        child: const Icon(Icons.arrow_back_rounded, size: 20),
                      ),
                    Expanded(
                      child: MouseRegion(
                        cursor: SystemMouseCursors.grab,
                        child: GestureDetector(
                          key: const ValueKey('window-drag'),
                          behavior: HitTestBehavior.opaque,
                          onPanStart: (_) => _window.invokeMethod<void>('drag'),
                          onDoubleTap: () =>
                              _window.invokeMethod<void>('maximizeOrRestore'),
                          child: Container(
                            alignment: Alignment.centerLeft,
                            padding: const EdgeInsets.only(left: 5, right: 6),
                            child: Text(
                              home ? 'Vaslesh Kon' : 'Advanced settings',
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: const TextStyle(
                                letterSpacing: -.4,
                                fontWeight: FontWeight.w700,
                                fontSize: 16,
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                    if (appearance != null)
                      _BarButton(
                        label: context.dark ? 'Light mode' : 'Dark mode',
                        onPressed: appearance.toggle,
                        child: AnimatedSwitcher(
                          duration: context.motion(180),
                          child: Icon(
                            context.dark
                                ? Icons.light_mode_outlined
                                : Icons.dark_mode_outlined,
                            key: ValueKey(context.dark),
                            size: 18,
                          ),
                        ),
                      ),
                    if (home)
                      _BarButton(
                        key: const ValueKey('advanced'),
                        label: 'Advanced settings',
                        onPressed: _advanced,
                        child: const Icon(Icons.tune_rounded, size: 20),
                      ),
                    SizedBox(
                      height: 18,
                      child: VerticalDivider(width: 20, color: context.line),
                    ),
                    _BarButton(
                      label: 'Minimize',
                      caption: true,
                      onPressed: () => _window.invokeMethod<void>('minimize'),
                      child: const Icon(Icons.remove_rounded, size: 17),
                    ),
                    _BarButton(
                      label: 'Close',
                      caption: true,
                      close: true,
                      onPressed: () => _window.invokeMethod<void>('close'),
                      child: const Icon(Icons.close_rounded, size: 16),
                    ),
                    const SizedBox(width: 12),
                  ],
                ),
              ),
            ),
            if (!home) ...[
              Padding(
                padding: const EdgeInsets.symmetric(
                  horizontal: 14,
                  vertical: 3,
                ),
                child: Row(
                  mainAxisAlignment: MainAxisAlignment.spaceEvenly,
                  children: [
                    for (final (target, title, icon) in _tabs)
                      if (target.index < widget.pages.length)
                        Flexible(
                          flex: target == AppPage.diagnostics && !narrow
                              ? 17
                              : 11,
                          child: Tooltip(
                            message: title,
                            child: TextButton(
                              key: ValueKey(target),
                              style: TextButton.styleFrom(
                                backgroundColor: page == target
                                    ? context.palette.secondaryContainer
                                    : null,
                                foregroundColor: page == target
                                    ? context.orangeInk
                                    : context.muted,
                                shape: RoundedRectangleBorder(
                                  borderRadius: BorderRadius.circular(11),
                                ),
                                padding: const EdgeInsets.symmetric(
                                  horizontal: 6,
                                  vertical: 10,
                                ),
                              ),
                              onPressed: () => _select(target.index),
                              child: narrow
                                  ? Icon(icon, size: 21, semanticLabel: title)
                                  : Text(
                                      title,
                                      style: const TextStyle(fontSize: 13),
                                    ),
                            ),
                          ),
                        ),
                  ],
                ),
              ),
              Divider(height: 1, color: context.line),
            ],
            Expanded(
              child: FocusTraversalGroup(
                key: _contentKey,
                child: AnimatedBuilder(
                  animation: _arrival,
                  builder: (_, child) {
                    final t = Curves.easeOutCubic.transform(_arrival.value);
                    return Opacity(
                      opacity: .55 + .45 * t,
                      child: Transform.translate(
                        offset: Offset(0, 7 * (1 - t)),
                        child: child,
                      ),
                    );
                  },
                  child: IndexedStack(
                    index: _page,
                    sizing: StackFit.expand,
                    children: [
                      for (final (i, view) in widget.pages.indexed)
                        TickerMode(
                          enabled: i == _page,
                          child: ExcludeFocus(
                            excluding: i != _page,
                            child: view,
                          ),
                        ),
                    ],
                  ),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

// Keep the full target stationary while its face changes on hover or press.
class _BarButton extends StatefulWidget {
  const _BarButton({
    super.key,
    required this.label,
    required this.child,
    required this.onPressed,
    this.caption = false,
    this.close = false,
  });
  final String label;
  final Widget child;
  final VoidCallback onPressed;
  final bool caption, close;

  @override
  State<_BarButton> createState() => _BarButtonState();
}

class _BarButtonState extends State<_BarButton> {
  bool hover = false, down = false;

  @override
  Widget build(BuildContext context) {
    final hot = hover || down;
    final color = widget.close && hot
        ? const Color(0xFFE43838)
        : hot
        ? context.palette.surfaceContainerHighest
        : widget.caption
        ? context.panel
        : Colors.transparent;
    return Tooltip(
      message: widget.label,
      waitDuration: const Duration(milliseconds: 550),
      child: InkWell(
        onTap: widget.onPressed,
        mouseCursor: SystemMouseCursors.click,
        customBorder: const CircleBorder(),
        splashFactory: NoSplash.splashFactory,
        hoverColor: Colors.transparent,
        highlightColor: Colors.transparent,
        onHover: (v) => setState(() => hover = v),
        onHighlightChanged: (v) {
          if (mounted) setState(() => down = v);
        },
        child: SizedBox.square(
          dimension: 38,
          child: Center(
            child: AnimatedContainer(
              duration: context.motion(150),
              curve: Curves.easeOutCubic,
              width: widget.caption ? 28 : 34,
              height: widget.caption ? 28 : 34,
              transformAlignment: Alignment.center,
              transform: Matrix4.diagonal3Values(
                down ? .91 : 1,
                down ? .91 : 1,
                1,
              ),
              decoration: BoxDecoration(shape: BoxShape.circle, color: color),
              child: TweenAnimationBuilder<Color?>(
                duration: context.motion(150),
                tween: ColorTween(
                  end: widget.close && hot
                      ? Colors.white
                      : hot
                      ? context.ink
                      : context.muted,
                ),
                builder: (_, color, child) => IconTheme.merge(
                  data: IconThemeData(color: color),
                  child: child!,
                ),
                child: Center(child: widget.child),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

const notAvailable = 'Not available yet';

/// Why actions that change the computer are off.
const readOnlyReason =
    'This version can only read. Setup and changes are not available yet.';

/// The scrolling body of a page.
class PageBody extends StatelessWidget {
  const PageBody({super.key, required this.children, this.controller});

  final List<Widget> children;
  final ScrollController? controller;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, constraints) => SingleChildScrollView(
      controller: controller,
      padding: EdgeInsets.all(constraints.maxWidth >= 620 ? 32 : 16),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: children,
      ),
    ),
  );
}

/// A page title whose actions move below it when there is no room beside it.
class PageHeader extends StatelessWidget {
  const PageHeader({
    super.key,
    required this.title,
    this.subtitle = '',
    required this.actions,
  });

  final String title;
  final String subtitle;
  final List<Widget> actions;

  @override
  // Grouped so Tab finishes the header before the page under it.
  Widget build(BuildContext context) => FocusTraversalGroup(
    child: SizedBox(
      width: double.infinity,
      child: Wrap(
        alignment: WrapAlignment.spaceBetween,
        spacing: 24,
        runSpacing: 12,
        children: [
          Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Semantics(
                header: true,
                child: Text(
                  title,
                  style: const TextStyle(
                    fontFamily: headingFont,
                    fontSize: 28,
                    fontWeight: FontWeight.w600,
                  ),
                ),
              ),
              if (subtitle.isNotEmpty)
                Text(
                  subtitle,
                  style: TextStyle(fontSize: 13, color: context.muted),
                ),
            ],
          ),
          Wrap(spacing: 10, runSpacing: 10, children: actions),
        ],
      ),
    ),
  );
}

/// An error, or with [error] off a plain remark.
class Notice extends StatelessWidget {
  const Notice(this.text, {super.key, this.error = true});

  final String text;
  final bool error;

  @override
  Widget build(BuildContext context) => Semantics(
    container: true,
    liveRegion: true,
    child: Container(
      padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 10),
      decoration: BoxDecoration(
        color: error ? context.palette.errorContainer : context.panel,
        borderRadius: BorderRadius.circular(8),
      ),
      child: Row(
        children: [
          Icon(
            error ? Icons.warning_amber : Icons.info_outline,
            size: 20,
            color: error ? context.palette.error : context.muted,
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Text(
              text,
              style: TextStyle(
                fontSize: 13,
                color: error ? context.palette.error : context.ink,
              ),
            ),
          ),
        ],
      ),
    ),
  );
}

/// The panel behind test results and log entries.
class Panel extends StatelessWidget {
  const Panel({super.key, required this.children});

  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Container(
    padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 16),
    decoration: BoxDecoration(
      color: context.panel,
      border: Border.all(color: context.line),
      borderRadius: BorderRadius.circular(10),
    ),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: children,
    ),
  );
}

enum EntryKind { ok, bad, info, heading }

/// One line of a test report or of the log.
@immutable
class Entry {
  const Entry(this.kind, this.text, {this.time = '', this.value = ''});

  final EntryKind kind;
  final String text;
  final String time;
  final String value;
}

class EntryRow extends StatelessWidget {
  const EntryRow(this.entry, {super.key});

  final Entry entry;

  @override
  Widget build(BuildContext context) {
    if (entry.kind == EntryKind.heading) {
      return Semantics(
        header: true,
        child: Padding(
          padding: const EdgeInsets.only(top: 8, bottom: 6),
          child: Text(
            entry.text,
            style: const TextStyle(fontSize: 15, fontWeight: FontWeight.w600),
          ),
        ),
      );
    }
    final (icon, iconLabel, iconColor, color) = switch (entry.kind) {
      EntryKind.ok => (Icons.check, 'OK', context.active, context.ink),
      EntryKind.bad => (
        Icons.warning_amber,
        'Problem',
        context.palette.error,
        context.palette.error,
      ),
      _ => (Icons.info_outline, null, context.muted, context.muted),
    };
    final style = TextStyle(fontSize: 13, color: color);
    return MergeSemantics(
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 3),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            if (entry.time.isNotEmpty)
              SizedBox(
                width: MediaQuery.textScalerOf(context).scale(66),
                child: Text(
                  entry.time,
                  style: TextStyle(fontSize: 12.5, color: context.muted),
                ),
              ),
            SizedBox(
              width: 26,
              child: Align(
                alignment: Alignment.centerLeft,
                child: Icon(
                  icon,
                  size: 16,
                  color: iconColor,
                  semanticLabel: iconLabel,
                ),
              ),
            ),
            Expanded(child: Text(entry.text, style: style)),
            if (entry.value.isNotEmpty) ...[
              const SizedBox(width: 8),
              Expanded(
                child: Text(
                  entry.value,
                  style: style,
                  textAlign: TextAlign.end,
                ),
              ),
            ],
          ],
        ),
      ),
    );
  }
}
