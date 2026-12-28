@TestOn('windows')
library;

import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:vasleshkon/engine/client.dart';
import 'package:vasleshkon/engine/ffi.dart';
import 'package:vasleshkon/engine/generated/v1.pb.dart';
import 'package:vasleshkon/features/status/controller.dart';
import 'package:vasleshkon/features/status/view.dart';

final _refresh = Command(id: 't1', refreshStatus: RefreshStatus());

Matcher _engineError(String part) => throwsA(
  isA<EngineException>().having((e) => e.message, 'message', contains(part)),
);

bool _hasRustc() {
  try {
    return Process.runSync('rustc', ['--version']).exitCode == 0;
  } on ProcessException {
    return false;
  }
}

/// A library that only reports ABI version 99.
String _buildOtherAbi() {
  final folder = Directory.systemTemp.createTempSync('vk_ffi_');
  final source = File('${folder.path}\\other.rs')
    ..writeAsStringSync(
      '#[unsafe(no_mangle)] pub extern "C" fn vk_abi_version() -> u32 { 99 }',
    );
  final library = '${folder.path}\\vk_client.dll';
  // Only the GNU toolchains know this flag. They need it to link without a separate MinGW.
  final host = '${Process.runSync('rustc', ['-vV']).stdout}';
  final build = Process.runSync('rustc', [
    '--edition=2024',
    '--crate-type=cdylib',
    if (host.contains('windows-gnu')) '-Clink-self-contained=yes',
    '-o',
    library,
    source.path,
  ]);
  expect(build.exitCode, 0, reason: '${build.stderr}');
  return library;
}

void main() {
  final dll = Platform.environment['VK_CLIENT_DLL'];
  final noDll = dll == null
      ? 'VK_CLIENT_DLL is not set. Build with `cargo build --locked -p '
            'vk-client` and point it at vk_client.dll.'
      : null;

  test('the library is looked for beside the executable only', () async {
    final folder = File(Platform.resolvedExecutable).parent.path;
    await expectLater(
      FfiEngineClient().send(_refresh),
      _engineError('$folder\\vk_client.dll is missing'),
    );
  });

  test('a library without the symbols is refused', () async {
    final system = Platform.environment['SystemRoot'];
    final client = FfiEngineClient(
      libraryPath: '$system\\System32\\version.dll',
    );
    await expectLater(client.send(_refresh), _engineError('cannot be used'));
  });

  test('a library with another ABI version is refused', () async {
    final client = FfiEngineClient(libraryPath: _buildOtherAbi());
    await expectLater(
      client.send(_refresh),
      _engineError('has ABI version 99'),
    );
  }, skip: _hasRustc() ? null : 'rustc is not on PATH, so no stub library');

  test('Rust answers with snapshots from one state owner', () async {
    final client = FfiEngineClient(libraryPath: dll);
    final first = (await client.send(_refresh)).snapshot;
    final second = (await client.send(_refresh)).snapshot;

    expect(first.epoch, isNotEmpty);
    expect(second.epoch, first.epoch);
    expect(second.seq, first.seq + 1);
    expect(first.phase, isNot(Phase.PHASE_UNSPECIFIED));
    await client.close();
  }, skip: noDll);

  test('a malformed request gets a typed failure', () async {
    final client = FfiEngineClient(libraryPath: dll);
    for (final (command, field) in [
      (Command(), 'id'),
      (Command(id: 't2'), 'action'),
    ]) {
      final reply = await client.send(command);
      expect(reply.failure.code, ErrorCode.ERROR_CODE_MALFORMED_REQUEST);
      expect(reply.failure.field_3, field);
    }
    await client.close();
  }, skip: noDll);

  test('the status page shows what Rust read', () async {
    final client = FfiEngineClient(libraryPath: dll);
    final controller = StatusController(client);
    final shown = Completer<void>();
    controller
      ..addListener(() {
        if (!shown.isCompleted) shown.complete();
      })
      ..connect();
    await shown.future;

    expect(
      controller.model.phase,
      isNot(anyOf(StatusPhase.loading, StatusPhase.readError)),
    );
    controller.dispose();
    await client.close();
  }, skip: noDll);
}
