import 'package:flutter/foundation.dart';

import '../engine/client.dart';
import '../engine/generated/v1.pb.dart';
import '../ui/shell.dart';
import 'status/view.dart';

int _reads = 0;

/// Sends a command that changes nothing. A lost connection comes back as a
/// failure, so callers have one path for everything that went wrong.
Future<Reply> ask(EngineClient client, Command command) async {
  command.id = '${DateTime.now().microsecondsSinceEpoch}-r${_reads++}';
  try {
    return await client.send(command);
  } on EngineException {
    return Reply(
      failure: Failure(code: ErrorCode.ERROR_CODE_SERVICE_UNAVAILABLE),
    );
  }
}

ActionError errorFor(ErrorCode code) => switch (code) {
  ErrorCode.ERROR_CODE_UNSUPPORTED => ActionError.unsupported,
  ErrorCode.ERROR_CODE_STALE_REVISION => ActionError.changed,
  ErrorCode.ERROR_CODE_PERMISSION_DENIED => ActionError.permissionDenied,
  ErrorCode.ERROR_CODE_PORT_BUSY => ActionError.portBusy,
  ErrorCode.ERROR_CODE_SERVICE_UNAVAILABLE => ActionError.serviceUnavailable,
  ErrorCode.ERROR_CODE_INCOMPATIBLE_VERSION => ActionError.incompatible,
  ErrorCode.ERROR_CODE_CONFIG_INVALID => ActionError.configInvalid,
  ErrorCode.ERROR_CODE_TEST_FAILED => ActionError.testFailed,
  ErrorCode.ERROR_CODE_CANCELLED => ActionError.cancelled,
  ErrorCode.ERROR_CODE_WINDOWS_COMPONENT => ActionError.windowsComponent,
  ErrorCode.ERROR_CODE_DNS_FAILED => ActionError.dnsFailed,
  ErrorCode.ERROR_CODE_FILES_MISSING => ActionError.filesMissing,
  ErrorCode.ERROR_CODE_SETUP_FAILED => ActionError.setupFailed,
  ErrorCode.ERROR_CODE_SETUP_UNFINISHED => ActionError.setupUnfinished,
  _ => ActionError.failed,
};

Entry entryFor(Line line) => Entry(
  switch (line.severity) {
    Severity.SEVERITY_GOOD => EntryKind.ok,
    Severity.SEVERITY_BAD => EntryKind.bad,
    Severity.SEVERITY_HEADING => EntryKind.heading,
    _ => EntryKind.info,
  },
  line.text,
  time: line.time,
);

/// Opens one of the project's pages. The engine holds the addresses. Null means
/// the browser was asked.
Future<ActionError?> openLink(EngineClient client, Link link) async {
  final reply = await ask(client, Command(openLink: OpenLink(link: link)));
  if (reply.hasSnapshot()) return null;
  return reply.failure.code == ErrorCode.ERROR_CODE_UNSUPPORTED
      ? ActionError.unsupported
      : ActionError.browserFailed;
}

/// A controller whose pending replies may arrive after it is gone.
class Controller extends ChangeNotifier {
  bool _disposed = false;

  bool get disposed => _disposed;

  void changed() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}
