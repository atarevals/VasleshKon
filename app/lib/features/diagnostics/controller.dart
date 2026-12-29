import 'dart:io'
    show Directory, File, FileSystemException, IOException, Platform;

import 'package:flutter/services.dart';

import '../../engine/client.dart';
import '../../engine/generated/v1.pb.dart';
import '../../ui/shell.dart';
import '../read.dart';
import '../status/controller.dart';
import '../status/view.dart';
import 'view.dart';

/// The connection test and the system check, which the status controller runs,
/// and their reports.
class DiagnosticsController extends Controller {
  DiagnosticsController(
    this._client,
    this._status, {
    Map<String, String>? environment,
  }) : _environment = environment ?? Platform.environment {
    _status.addListener(changed);
  }

  final EngineClient _client;
  final StatusController _status;

  /// Where the user's folders are.
  final Map<String, String> _environment;
  bool _busy = false;
  String _hint = '';
  ActionError? _error;

  /// The hint and the error belong to the system check, not to the test.
  bool _system = false;

  /// The masked report text, or null when the engine could not give one.
  Future<String?> report(ReportKind kind) async {
    _busy = true;
    _hint = '';
    _error = null;
    _system =
        kind == ReportKind.REPORT_KIND_SYSTEM ||
        kind == ReportKind.REPORT_KIND_SYSTEM_JSON;
    changed();
    final reply = await ask(_client, Command(getReport: GetReport(kind: kind)));
    if (disposed) return null;
    _busy = false;
    if (!reply.hasReport()) _error = errorFor(reply.failure.code);
    changed();
    return reply.hasReport() ? reply.report : null;
  }

  /// False when the clipboard refused the text.
  Future<bool> copy(String text, {required String done}) async {
    try {
      await Clipboard.setData(ClipboardData(text: text));
    } on PlatformException {
      return false;
    }
    _hint = done;
    changed();
    return true;
  }

  /// True when the connection report is on the clipboard.
  Future<bool> copyReport() =>
      _copyReport(ReportKind.REPORT_KIND_CONNECTION, 'Report copied.');

  Future<bool> _copyReport(ReportKind kind, String done) async {
    final text = await report(kind);
    if (text == null || disposed) return false;
    if (await copy(text, done: done)) return true;
    _error = ActionError.copyFailed;
    changed();
    return false;
  }

  /// False when the user cancelled the check. One that could not run still
  /// leaves the last failed change to report.
  Future<bool> checkSystem() async {
    _hint = '';
    _error = null;
    await _status.checkSystem();
    return !disposed && _status.check.error != ActionError.cancelled;
  }

  /// Checks first when there is nothing to report, or when [again] is set.
  Future<void> copyDebugReport({bool again = false}) async {
    if ((again || !_status.check.ran) && !await checkSystem()) return;
    await _copyReport(ReportKind.REPORT_KIND_SYSTEM, 'Debug report copied.');
  }

  /// Saves the debug report as text and as JSON. Nothing is sent anywhere.
  Future<void> exportReport() async {
    if (!_status.check.ran && !await checkSystem()) return;
    final text = await report(ReportKind.REPORT_KIND_SYSTEM);
    if (text == null || disposed) return;
    final json = await report(ReportKind.REPORT_KIND_SYSTEM_JSON);
    if (json == null || disposed) return;
    final now = DateTime.now().toIso8601String().substring(0, 19);
    final time = now.replaceAll(RegExp('[-:]'), '').replaceAll('T', '-');
    final name = 'VasleshKon-diagnostics-$time';
    try {
      final (folder, shown) = _exportFolder();
      folder.createSync(recursive: true);
      final path = '${folder.path}${Platform.pathSeparator}$name';
      File('$path.txt').writeAsStringSync(text);
      File('$path.json').writeAsStringSync(json);
      _hint = 'Saved as $shown\\$name.txt and .json.';
    } on IOException {
      _error = ActionError.exportFailed;
    }
    changed();
  }

  /// The folder, and how to name it without the user's name.
  (Directory, String) _exportFolder() {
    final slash = Platform.pathSeparator;
    final downloads = Directory(
      '${_environment['USERPROFILE']}${slash}Downloads',
    );
    if (downloads.existsSync()) return (downloads, 'Downloads');
    final local = _environment['LOCALAPPDATA'];
    if (local == null) throw const FileSystemException('No folder to save in');
    return (
      Directory('$local${slash}VasleshKon'),
      r'%LOCALAPPDATA%\VasleshKon',
    );
  }

  @override
  void dispose() {
    _status.removeListener(changed);
    super.dispose();
  }

  Future<void> openIssueForm() async {
    final error = await openLink(_client, Link.LINK_CONNECTION_ISSUE);
    if (disposed) return;
    _system = false;
    _error = error;
    changed();
  }

  DiagnosticsViewModel get model {
    final test = _status.test;
    final check = _status.check;
    final testing = _status.running == test;
    final checking = _status.running == check;
    return DiagnosticsViewModel(
      available: true,
      running: testing,
      hasRun: test.ran || test.error != null,
      canStart: _status.live && !_status.busy,
      canCancel: testing && _status.canCancel,
      rows: _rows(test),
      canCopy: !_busy,
      canDiscord: !_busy,
      canReport: !_busy && !testing,
      cancelled: test.error == ActionError.cancelled,
      hint: _system ? '' : _hint,
      error: _message(_system ? null : _error, test),
      check: CheckViewModel(
        running: checking,
        hasRun: check.ran || check.error != null,
        canCancel: checking && _status.canCancel,
        // Without a finished check, a report starts with one.
        canReport: !_busy && (check.ran || (_status.live && !_status.busy)),
        cancelled: check.error == ActionError.cancelled,
        rows: _rows(check),
        hint: _system ? _hint : '',
        error: _message(_system ? _error : null, check),
      ),
    );
  }

  static List<Entry> _rows(TestRun run) => [
    for (final line in run.lines) _row(entryFor(line)),
  ];

  static String _message(ActionError? error, TestRun run) =>
      switch (error ?? run.error) {
        null || ActionError.cancelled => '',
        final error => error.message,
      };

  // As the original split its printed lines.
  static final _result = RegExp(r'^(.{2,48}?): ([^:]{2,40})$');

  static Entry _row(Entry entry) {
    final match = _result.firstMatch(entry.text);
    if (match == null || entry.kind == EntryKind.heading) return entry;
    return Entry(entry.kind, match[1]!, value: match[2]!);
  }
}
