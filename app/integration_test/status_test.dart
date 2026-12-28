// The real window against the real vk_client.dll, which only reads this PC.
//
//   flutter test integration_test/status_test.dart -d windows \
//     --dart-define=VK_CLIENT_DLL=<path to vk_client.dll>
//
// Links are never activated and the clipboard is faked, so nothing outside the
// window changes.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vasleshkon/engine/ffi.dart';
import 'package:vasleshkon/main.dart';

const _defined = String.fromEnvironment('VK_CLIENT_DLL');

const _pages = [
  'Status',
  'Connection test',
  'Details',
  'Log',
  'Settings',
  'Help',
];
const _tabs = ['General', 'DNS', 'Method', 'Maintenance'];

Future<void> _wait(WidgetTester tester, [int milliseconds = 500]) =>
    tester.pump(Duration(milliseconds: milliseconds));

Future<void> _launch(
  WidgetTester tester, {
  required String library,
  double width = 1100,
  double scale = 1,
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = Size(width, 640);
  tester.platformDispatcher.textScaleFactorTestValue = scale;
  addTearDown(tester.view.reset);
  addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
  tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
    SystemChannels.platform,
    (call) async => null,
  );
  await tester.pumpWidget(
    MainApp(
      key: UniqueKey(),
      client: FfiEngineClient(libraryPath: library),
    ),
  );
  // The first replies come from a background isolate.
  for (var i = 0; i < 6; i++) {
    await _wait(tester);
  }
}

Future<void> _key(WidgetTester tester, LogicalKeyboardKey key) async {
  // Flutter drops keyboard focus while its window is behind another one.
  tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
  await tester.sendKeyEvent(key);
  // A fading highlight needs a second frame before it shows.
  await _wait(tester, 100);
  // The window may have lost focus to another one meanwhile. This restores it.
  await _wait(tester, 300);
  final focus = FocusManager.instance;
  if (focus.primaryFocus?.context == null) {
    // Another window took the focus meanwhile. This takes it back.
    focus.rootScope.focusedChild?.requestFocus();
    await _wait(tester, 300);
  }
}

Future<void> _open(WidgetTester tester, String destination) async {
  final advanced = find.byKey(const ValueKey('advanced'));
  if (destination == 'Status') {
    if (advanced.evaluate().isNotEmpty) return;
    await tester.tap(find.byTooltip('Back to home'));
  } else {
    if (advanced.evaluate().isNotEmpty) {
      await tester.tap(advanced);
      await _wait(tester);
    }
    await tester.tap(find.byTooltip(destination));
  }
  await _wait(tester);
}

/// Text that is cut off, or that lies on top of other text.
List<String> _unreadable(WidgetTester tester) {
  final problems = <String>[];
  final shown = <(String, Rect)>[];
  for (final element in find.byType(RichText).evaluate()) {
    final paragraph = element.renderObject! as RenderParagraph;
    final text = paragraph.text.toPlainText();
    final cut =
        paragraph.didExceedMaxLines ||
        paragraph.getMaxIntrinsicHeight(paragraph.size.width) >
            paragraph.size.height + 1;
    if (cut) problems.add('cut: "$text"');

    var rect = paragraph.localToGlobal(Offset.zero) & paragraph.size;
    // What a scroll view has moved out of sight covers nothing.
    final viewport = Scrollable.maybeOf(element)?.context.findRenderObject();
    if (viewport is RenderBox) {
      rect = rect.intersect(
        viewport.localToGlobal(Offset.zero) & viewport.size,
      );
    }
    if (rect.width > 0 && rect.height > 0) shown.add((text, rect.deflate(1)));
  }
  for (var i = 0; i < shown.length; i++) {
    for (var j = i + 1; j < shown.length; j++) {
      if (shown[i].$2.overlaps(shown[j].$2)) {
        problems.add('overlap: "${shown[i].$1}" and "${shown[j].$1}"');
      }
    }
  }
  return problems;
}

/// Controls a screen reader could activate but not name.
List<String> _unnamed(WidgetTester tester) {
  final problems = <String>[];
  void visit(SemanticsNode node) {
    final data = node.getSemanticsData();
    // A merged node is read as part of its parent, which has the name.
    if (!node.isMergedIntoParent &&
        data.hasAction(SemanticsAction.tap) &&
        !data.flagsCollection.isHidden &&
        data.label.isEmpty &&
        data.tooltip.isEmpty &&
        data.value.isEmpty) {
      problems.add('unnamed control at ${node.rect}');
    }
    node.visitChildren((child) {
      visit(child);
      return true;
    });
  }

  visit(
    tester.binding.renderViews.first.owner!.semanticsOwner!.rootSemanticsNode!,
  );
  return problems;
}

/// The first text of the focused control.
String _focused() {
  String? label;
  void visit(Element element) {
    if (label != null) return;
    if (element.widget case Text(:final data?)) {
      label = data;
    } else {
      element.visitChildren(visit);
    }
  }

  final focus = FocusManager.instance.primaryFocus;
  focus?.context?.visitChildElements(visit);
  return label ?? '';
}

Future<(int, Uint8List)> _pixels(WidgetTester tester) async {
  final view = tester.binding.renderViews.first;
  // ignore: invalid_use_of_protected_member
  final layer = view.layer! as OffsetLayer;
  final image = await layer.toImage(view.paintBounds);
  final data = await image.toByteData(format: ui.ImageByteFormat.rawRgba);
  return (image.width, data!.buffer.asUint8List());
}

bool _differs((int, Uint8List) a, (int, Uint8List) b, Rect area) {
  final (width, first) = a;
  final second = b.$2;
  final height = first.length ~/ 4 ~/ width;
  for (var y = area.top.floor(); y < area.bottom.ceil(); y++) {
    for (var x = area.left.floor(); x < area.right.ceil(); x++) {
      if (x < 0 || y < 0 || x >= width || y >= height) continue;
      final at = (y * width + x) * 4;
      for (var c = 0; c < 3; c++) {
        if ((first[at + c] - second[at + c]).abs() > 8) return true;
      }
    }
  }
  return false;
}

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  final library = _defined.isNotEmpty
      ? _defined
      : Platform.environment['VK_CLIENT_DLL'] ?? '';

  setUpAll(() {
    expect(File(library).existsSync(), isTrue, reason: 'set VK_CLIENT_DLL');
  });

  for (final width in [1100.0, 360.0]) {
    for (final scale in [1.0, 2.0]) {
      testWidgets('every page by mouse at $width, text $scale', (tester) async {
        final semantics = tester.ensureSemantics();
        await _launch(tester, library: library, width: width, scale: scale);
        final problems = <String>[];
        void check(String where) {
          for (final problem in [..._unreadable(tester), ..._unnamed(tester)]) {
            problems.add('$where: $problem');
          }
        }

        for (final page in _pages) {
          await _open(tester, page);
          check(page);
          if (page == 'Settings') {
            for (final tab in _tabs.skip(1)) {
              await tester.ensureVisible(find.widgetWithText(ChoiceChip, tab));
              await _wait(tester);
              await tester.tap(find.widgetWithText(ChoiceChip, tab));
              await _wait(tester);
              check('$page $tab');
            }
          }
        }
        expect(problems, isEmpty, reason: problems.join('\n'));
        semantics.dispose();
      });
    }

    testWidgets('keyboard alone at $width', (tester) async {
      await _launch(tester, library: library, width: width);
      final invisible = <String>[];

      // Keyboard entry to the advanced tabs.
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await _key(tester, LogicalKeyboardKey.comma);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      for (final page in [..._pages.skip(1), _pages.first]) {
        var reached = false;
        for (var i = 0; i < 40 && !reached; i++) {
          await _key(tester, LogicalKeyboardKey.tab);
          final label = page == 'Status' ? 'Back to home' : page;
          final candidate = find.byTooltip(label).first;
          reached = FocusManager.instance.primaryFocus!.rect.overlaps(
            tester.getRect(candidate),
          );
        }
        expect(reached, isTrue, reason: 'Tab never reached $page');
        await _key(tester, LogicalKeyboardKey.enter);

        // One round of the page: every control has to look focused.
        final seen = <String>{};
        var before = await _pixels(tester);
        for (var i = 0; i < 40; i++) {
          await _key(tester, LogicalKeyboardKey.tab);
          final focus = FocusManager.instance.primaryFocus!;
          final key = '${_focused()} ${focus.rect.topLeft}';
          if (!seen.add(key)) break;
          final after = await _pixels(tester);
          if (!_differs(before, after, focus.rect.inflate(4))) {
            invisible.add('$page: ${_focused()}');
          }
          before = after;
        }
        expect(seen.length, greaterThan(1), reason: page);
      }
      expect(invisible, isEmpty, reason: invisible.join('\n'));
    });
  }

  testWidgets('a dialog opens with Enter and closes with Escape', (
    tester,
  ) async {
    await _launch(tester, library: library);
    await _open(tester, 'Connection test');
    for (var i = 0; i < 40 && _focused() != 'Discord diagnostics'; i++) {
      await _key(tester, LogicalKeyboardKey.tab);
    }
    // Never press Enter on anything else: other buttons can change the machine.
    expect(_focused(), 'Discord diagnostics');
    await _key(tester, LogicalKeyboardKey.enter);
    for (var i = 0; i < 6; i++) {
      await _wait(tester);
    }
    expect(find.byType(AlertDialog), findsOneWidget);
    await _key(tester, LogicalKeyboardKey.escape);
    await _wait(tester);
    expect(find.byType(AlertDialog), findsNothing);
  });

  testWidgets('without the engine library every page says so', (tester) async {
    final missing = '${Directory.systemTemp.path}\\no-such-vk_client.dll';
    await _launch(tester, library: missing);
    expect(find.text('Could not read status'), findsOneWidget);
    expect(find.textContaining('Extract the whole VasleshKon ZIP'), findsOne);
    expect(find.text('Try again'), findsOneWidget);
    for (final page in _pages.skip(1)) {
      await _open(tester, page);
    }
    await _open(tester, 'Log');
    expect(find.textContaining('not responding'), findsOneWidget);
    await _open(tester, 'Settings');
    expect(find.textContaining('not responding'), findsOneWidget);
  });
}
