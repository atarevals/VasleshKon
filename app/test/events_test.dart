import 'dart:typed_data';

import 'package:fixnum/fixnum.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:vasleshkon/engine/client.dart';
import 'package:vasleshkon/engine/ffi.dart';
import 'package:vasleshkon/engine/generated/v1.pb.dart';

/// The library's two calls, with a queue the test fills.
class _Library {
  final queue = <Event>[];
  var reads = 0;
  var broken = false;
  var active = 'diagnose-1';

  FfiEngineClient client() => FfiEngineClient(
    libraryPath: 'unused',
    invoke: (path, request) async {
      final command = Command.fromBuffer(request);
      if (command.hasRefreshStatus()) {
        return Reply(snapshot: Snapshot(activeOperation: active))
            .writeToBuffer();
      }
      return Reply(
        accepted: Accepted(operationId: 'diagnose-1'),
        commandId: command.id,
      ).writeToBuffer();
    },
    drain: (path) async {
      reads++;
      if (broken) throw const EngineException('gone');
      final waiting = [for (final event in queue) event.writeToBuffer()];
      queue.clear();
      return waiting.cast<Uint8List>();
    },
  );
}

Event _line(int seq) => Event(
  seq: Int64(seq),
  operationId: 'diagnose-1',
  line: Line(text: 'line $seq'),
);

Event _finished(int seq) =>
    Event(seq: Int64(seq), operationId: 'diagnose-1', finished: Finished());

Command _diagnose() => Command(diagnose: Diagnose());

const _tick = Duration(milliseconds: 250);

void main() {
  testWidgets('nothing is read while no operation is open', (tester) async {
    final library = _Library();
    final client = library.client();
    await tester.pump(const Duration(seconds: 5));
    expect(library.reads, 0);
    await client.close();
  });

  testWidgets('events queued before the first read all arrive in order', (
    tester,
  ) async {
    final library = _Library()..queue.addAll([_line(1), _line(2)]);
    final client = library.client();
    final seen = <int>[];
    client.events.listen((event) => seen.add(event.seq.toInt()));

    await client.send(_diagnose());
    await tester.pump(_tick);
    library.queue.addAll([_line(3), _finished(4)]);
    await tester.pump(_tick);
    expect(seen, [1, 2, 3, 4]);

    // Idle again: the end of the operation stops the reads.
    final reads = library.reads;
    await tester.pump(const Duration(seconds: 5));
    expect(library.reads, reads);
    await client.close();
  });

  testWidgets('cancel does not reopen a finished operation', (tester) async {
    final library = _Library()..queue.add(_finished(1));
    final client = library.client();
    await client.send(_diagnose());
    await tester.pump(_tick);

    final reads = library.reads;
    await client.send(Command(cancel: Cancel(operationId: 'diagnose-1')));
    await tester.pump(const Duration(seconds: 5));
    expect(library.reads, reads);
    await client.close();
  });

  testWidgets('a dead helper does not leave the reads running', (tester) async {
    final library = _Library();
    final client = library.client();
    await client.send(_diagnose());
    // While the snapshot shows the operation, the reads go on.
    await client.send(Command(refreshStatus: RefreshStatus()));
    await tester.pump(const Duration(seconds: 5));
    final running = library.reads;
    expect(running, greaterThan(20));

    library.active = '';
    await client.send(Command(refreshStatus: RefreshStatus()));
    await tester.pump(const Duration(seconds: 5));
    final reads = library.reads;
    await tester.pump(const Duration(seconds: 5));
    expect(library.reads, reads);
    await client.close();
  });

  testWidgets('closing stops the reads', (tester) async {
    final library = _Library();
    final client = library.client();
    await client.send(_diagnose());
    await tester.pump(_tick);
    await client.close();

    await tester.pump(_tick);
    final reads = library.reads;
    await tester.pump(const Duration(seconds: 5));
    expect(library.reads, reads);
  });

  testWidgets('a failing read reports the loss and stops', (tester) async {
    final library = _Library()..broken = true;
    final client = library.client();
    final errors = <Object>[];
    client.events.listen((_) {}, onError: errors.add);

    await client.send(_diagnose());
    await tester.pump(const Duration(seconds: 5));
    expect(errors.single, isA<EngineException>());
    expect(library.reads, 1);
    await client.close();
  });
}
