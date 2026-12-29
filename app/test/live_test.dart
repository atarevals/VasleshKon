import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:vasleshkon/engine/ffi.dart';
import 'package:vasleshkon/engine/generated/v1.pbenum.dart';
import 'package:vasleshkon/features/diagnostics/controller.dart';
import 'package:vasleshkon/features/log/controller.dart';
import 'package:vasleshkon/features/settings/controller.dart';
import 'package:vasleshkon/features/settings/view.dart';
import 'package:vasleshkon/features/status/controller.dart';
import 'package:vasleshkon/features/status/view.dart';

/// The controllers against the real library. Only reads: nothing here changes the
/// machine or tests the connection.
void main() {
  final dll = Platform.environment['VK_CLIENT_DLL'];

  test('every page has something real to show', () async {
    final client = FfiEngineClient(libraryPath: dll);
    final status = StatusController(client)..connect();
    final draft = DraftController(client, status);
    final log = LogController(client);
    final diagnostics = DiagnosticsController(client, status);

    Future<void> until(bool Function() ready) async {
      for (var i = 0; i < 200 && !ready(); i++) {
        await Future<void>.delayed(const Duration(milliseconds: 50));
      }
      expect(ready(), isTrue);
    }

    await draft.load();
    await until(() => status.snapshot != null);
    await until(() => draft.model.setup != SetupButton.none);
    expect(status.model.phase, isNot(StatusPhase.readError));
    expect(status.model.latestEvent, isNotEmpty);

    // Every offered id has its own name in the app.
    expect(draft.model.dnsChoices, dnsIds);
    expect(draft.model.methods, methodIds);
    expect(draft.model.error, isEmpty);

    await log.load();
    expect(log.model.error, isEmpty);
    expect(log.model.summary, isNotEmpty);
    expect(log.model.entries, isNotEmpty);

    for (final kind in [
      ReportKind.REPORT_KIND_CONNECTION,
      ReportKind.REPORT_KIND_DISCORD,
      ReportKind.REPORT_KIND_SYSTEM,
      ReportKind.REPORT_KIND_SYSTEM_JSON,
    ]) {
      expect(await diagnostics.report(kind), isNotEmpty);
      expect(diagnostics.model.error, isEmpty);
      expect(diagnostics.model.check.error, isEmpty);
    }

    draft.dispose();
    status.dispose();
    await client.close();
  }, skip: dll == null ? 'VK_CLIENT_DLL is not set.' : false);
}
