import 'dart:io';

import 'package:fixnum/fixnum.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:protobuf/protobuf.dart';
import 'package:vasleshkon/engine/generated/v1.pb.dart';
import 'package:vasleshkon/features/settings/view.dart';

// The Rust contract test checks the same file, which proves that both languages agree.
final golden = {
  for (final line in File('../crates/wire/tests/golden.txt').readAsLinesSync())
    line.split(' ').first: line.split(' ').last,
};

String hex(GeneratedMessage message) => message
    .writeToBuffer()
    .map((byte) => byte.toRadixString(16).padLeft(2, '0'))
    .join();

Failure failure() => Failure(
  code: ErrorCode.ERROR_CODE_PORT_BUSY,
  retryable: true,
  field_3: 'port',
  lastRevision: Int64(8),
  detail: 'port 443 is in use',
);

Snapshot snapshot() => Snapshot(
  epoch: 'w1',
  seq: Int64(6),
  revision: Int64(9),
  phase: Phase.PHASE_RUNNING,
  services: [Service.SERVICE_DISCORD, Service.SERVICE_ROBLOX],
  routes: Routes(hosts: true, dnsRule: true, systemDnsCloudflare: true),
  startup: Startup.STARTUP_AUTOMATIC,
  bridge: BridgeState.BRIDGE_STATE_ON,
  applied: Settings(
    mode: 'auto',
    learnedMethod: 'split',
    dns: 'cloudflare',
    bridge: true,
    tray: true,
    problemsOnlyLog: true,
  ),
  problem: Problem(portOwner: 'nginx'),
  actions: AvailableActions(
    setup: SetupAction.SETUP_ACTION_REPAIR,
    canStart: true,
    canStop: true,
    canRemove: true,
    canFixDiscord: true,
  ),
  activeOperation: 'op9',
  unknownFacts: ['service', 'hosts'],
);

void main() {
  final messages = <String, GeneratedMessage>{
    // Minor version 0 is left out. Dart writes an explicit zero, Rust never does.
    'hello': Hello(
      abiVersion: 1,
      protocolMajor: 1,
      build: '3.0.0-dev',
      epoch: 'w1',
    ),
    'command': Command(id: 's2', expectedRevision: Int64(8), start: Start()),
    'reply': Reply(commandId: 's2', snapshot: snapshot()),
    'event': Event(
      epoch: 'w1',
      seq: Int64(5),
      operationId: 'op9',
      failed: failure(),
    ),
  };

  test('the golden file covers the same messages', () {
    expect(golden.keys, [...messages.keys, 'catalog']);
  });

  test('the settings page offers exactly what Rust does', () {
    final hex = golden['catalog']!;
    final catalog = Catalog.fromBuffer([
      for (var at = 0; at < hex.length; at += 2)
        int.parse(hex.substring(at, at + 2), radix: 16),
    ]);
    expect(dnsIds, catalog.dns);
    expect(methodIds, catalog.modes);
  });

  for (final MapEntry(key: name, value: message) in messages.entries) {
    test('$name matches the bytes Rust writes and survives a round trip', () {
      expect(hex(message), golden[name]);
      final decoded = message.createEmptyInstance()
        ..mergeFromBuffer(message.writeToBuffer());
      expect(decoded, message);
    });
  }

  test('damaged bytes throw a protobuf error', () {
    expect(
      () => Reply.fromBuffer([0x0a, 0x05, 0x73]),
      throwsA(isA<InvalidProtocolBufferException>()),
    );
  });
}
