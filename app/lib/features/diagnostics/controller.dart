import 'package:flutter/services.dart';

import '../../engine/client.dart';
import '../../engine/generated/v1.pb.dart';
import '../../ui/shell.dart';
import '../read.dart';
import '../status/controller.dart';
import '../status/view.dart';
import 'view.dart';

/// The connection test, which the status controller runs, and the two reports.
class DiagnosticsController extends Controller {
  DiagnosticsController(this._client, this._status) {
    _status.addListener(changed);
  }

  final EngineClient _client;
  final StatusController _status;
  bool _busy = false;
  String _hint = '';
  ActionError? _error;

  /// The masked report text, or null when the engine could not give one.
  Future<String?> report(ReportKind kind) async {
    _busy = true;
    _hint = '';
    _error = null;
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
  Future<bool> copyReport() async {
    final text = await report(ReportKind.REPORT_KIND_CONNECTION);
    if (text == null || disposed) return false;
    if (await copy(text, done: 'Report copied.')) return true;
    _error = ActionError.copyFailed;
    changed();
    return false;
  }

  @override
  void dispose() {
    _status.removeListener(changed);
    super.dispose();
  }

  Future<void> openIssueForm() async {
    final error = await openLink(_client, Link.LINK_CONNECTION_ISSUE);
    if (disposed) return;
    _error = error;
    changed();
  }

  DiagnosticsViewModel get model {
    return DiagnosticsViewModel(
      available: true,
      running: _status.testing,
      hasRun: _status.testRan || _status.testError != null,
      canStart: _status.live && !_status.busy,
      canCancel: _status.testing && _status.canCancel,
      rows: [for (final line in _status.testLines) _row(entryFor(line))],
      canCopy: !_busy,
      canDiscord: !_busy,
      canReport: !_busy && !_status.testing,
      cancelled: _status.testError == ActionError.cancelled,
      hint: _hint,
      error: switch (_error ?? _status.testError) {
        null || ActionError.cancelled => '',
        final error => error.message,
      },
    );
  }

  // As the original split its printed lines.
  static final _result = RegExp(r'^(.{2,48}?): ([^:]{2,40})$');

  static Entry _row(Entry entry) {
    final match = _result.firstMatch(entry.text);
    if (match == null || entry.kind == EntryKind.heading) return entry;
    return Entry(entry.kind, match[1]!, value: match[2]!);
  }
}
