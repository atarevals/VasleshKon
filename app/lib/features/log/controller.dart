import 'package:flutter/services.dart';

import '../../engine/client.dart';
import '../../engine/generated/v1.pb.dart';
import '../../ui/shell.dart';
import '../read.dart';
import '../status/view.dart';
import 'view.dart';

class LogController extends Controller {
  LogController(this._client);

  final EngineClient _client;
  bool _loaded = false;
  bool _busy = false;
  bool _issuesOnly = false;
  bool _copied = false;
  List<Entry> _entries = const [];
  String _summary = '';
  ActionError? _error;
  int _asked = 0;

  /// A [quiet] read is the timer's: it shows no progress, and says nothing
  /// unless the entries changed.
  Future<void> load({bool quiet = false}) async {
    if (quiet && _busy) return;
    final asked = ++_asked;
    if (!quiet) {
      _busy = true;
      _copied = false;
      changed();
    }
    final before = _shown;
    final reply = await ask(
      _client,
      Command(readLog: ReadLog(issuesOnly: _issuesOnly)),
    );
    // A newer read is on its way.
    if (disposed || asked != _asked) return;
    _busy = false;
    _loaded = true;
    if (reply.hasLog()) {
      _error = null;
      _summary = reply.log.summary;
      _entries = [for (final line in reply.log.rows) entryFor(line)];
    } else {
      _error = errorFor(reply.failure.code);
      _summary = '';
      _entries = const [];
    }
    final same = before == _shown;
    if (quiet && same) return;
    if (!same) _copied = false;
    changed();
  }

  String get _shown => [
    _summary,
    _error,
    for (final entry in _entries) '${entry.time} ${entry.text}',
  ].join('\n');

  void toggleIssuesOnly() {
    _issuesOnly = !_issuesOnly;
    load();
  }

  Future<void> copy() async {
    final reply = await ask(
      _client,
      Command(getReport: GetReport(kind: ReportKind.REPORT_KIND_LOG)),
    );
    if (disposed) return;
    if (reply.hasReport()) {
      try {
        await Clipboard.setData(ClipboardData(text: reply.report));
        _copied = true;
        _error = null;
      } on PlatformException {
        _error = ActionError.copyFailed;
      }
    } else {
      _error = errorFor(reply.failure.code);
    }
    changed();
  }

  LogViewModel get model => LogViewModel(
    available: _loaded || _busy,
    busy: _busy,
    issuesOnly: _issuesOnly,
    entries: _entries,
    summary: _summary,
    copied: _copied,
    error: _error?.message ?? '',
  );
}
