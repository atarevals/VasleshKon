import 'dart:io';

import 'package:flutter/services.dart';

import 'package:material_ui/material_ui.dart';

import 'engine/client.dart';
import 'engine/ffi.dart';
import 'ui/pages.dart';
import 'ui/theme.dart';

File? _appearanceFile() {
  final root = Platform.environment['LOCALAPPDATA'];
  if (!Platform.isWindows || root == null || root.isEmpty) return null;
  return File('$root\\VasleshKon\\appearance.txt');
}

void main(List<String> args) {
  var light = false;
  final file = _appearanceFile();
  try {
    if (file != null && file.existsSync()) {
      light = file.readAsStringSync().trim() == 'light';
    }
  } on IOException {
    // Appearance is optional, even on a locked-down profile.
  }
  runApp(
    MainApp(
      client: FfiEngineClient(),
      initialLight: light,
      preference: file,
      advanced: args.contains('--advanced'),
      exitRequested: args.contains('--exit'),
    ),
  );
}

class MainApp extends StatefulWidget {
  const MainApp({
    super.key,
    this.client,
    this.initialLight = false,
    this.preference,
    this.advanced = false,
    this.exitRequested = false,
  });

  final EngineClient? client;
  final bool initialLight;
  final File? preference;
  final bool advanced;
  final bool exitRequested;

  @override
  State<MainApp> createState() => _MainAppState();
}

class _MainAppState extends State<MainApp> {
  late bool _light = widget.initialLight;
  final _day = appTheme(light: true);
  final _night = appTheme();

  @override
  void initState() {
    super.initState();
    _caption();
  }

  Future<void> _caption() async {
    if (!Platform.isWindows) return;
    try {
      await const MethodChannel('vasleshkon/appearance')
          .invokeMethod<void>(_light ? 'light' : 'dark');
    } on MissingPluginException {
      // Widget tests and older runners have no native caption handler.
    }
  }

  void _toggle() {
    setState(() => _light = !_light);
    _caption();
    final file = widget.preference;
    if (file == null) return;
    try {
      file.parent.createSync(recursive: true);
      file.writeAsStringSync(_light ? 'light' : 'dark');
    } on IOException {
      // Keep the selected appearance for this session.
    }
  }

  @override
  Widget build(BuildContext context) => Appearance(
    toggle: _toggle,
    child: MaterialApp(
      title: 'VasleshKon',
      debugShowCheckedModeBanner: false,
      theme: _day,
      darkTheme: _night,
      themeMode: _light ? ThemeMode.light : ThemeMode.dark,
      themeAnimationDuration: const Duration(milliseconds: 220),
      home: Pages(
        client: widget.client,
        advanced: widget.advanced,
        exitRequested: widget.exitRequested,
      ),
    ),
  );
}
