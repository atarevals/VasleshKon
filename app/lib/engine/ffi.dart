import 'dart:async';
import 'dart:ffi';
import 'dart:io';
import 'dart:isolate';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';
import 'package:protobuf/protobuf.dart';

import 'client.dart';
import 'generated/v1.pb.dart';

const _abiVersion = 1;

/// Talks to the Rust client library that ships beside the executable.
class FfiEngineClient implements EngineClient {
  /// [libraryPath] is for tests. The app only ever loads its own copy, by full
  /// path, so Windows never searches for it. [invoke] and [drain] replace the
  /// library calls in tests.
  FfiEngineClient({
    String? libraryPath,
    Future<Uint8List> Function(String path, Uint8List request)? invoke,
    Future<List<Uint8List>> Function(String path)? drain,
  }) : _invokeLibrary = invoke ?? _invokeInIsolate,
       _drain = drain ?? _drainInIsolate,
       _path =
           libraryPath ??
           '${File(Platform.resolvedExecutable).parent.path}'
               '${Platform.pathSeparator}vk_client.dll';

  static const _pollEvery = Duration(milliseconds: 100);
  // Two seconds: far longer than an end takes to follow the snapshot.
  static const _readsAfterGone = 20;

  final String _path;
  final Future<Uint8List> Function(String path, Uint8List request)
  _invokeLibrary;
  final Future<List<Uint8List>> Function(String path) _drain;

  // Operations that were accepted and have not ended. The queue is read only
  // while there is one.
  final _running = <String>{};
  // An end can be read before the Accepted reply that opens its operation.
  final _ended = <String>{};
  // Operations a snapshot no longer shows, with the reads they have left. A
  // helper that died sends no end for them.
  final _gone = <String, int>{};
  bool _polling = false;
  bool _closed = false;

  final _events = StreamController<Event>.broadcast();

  @override
  Stream<Event> get events => _events.stream;

  @override
  Future<Reply> send(Command command) async {
    final watched = {..._running};
    // A new change may reuse the id of one that ended long ago.
    if (_startsOperation(command)) _ended.clear();
    final reply = await _invokeLibrary(_path, command.writeToBuffer());
    final Reply decoded;
    try {
      decoded = Reply.fromBuffer(reply);
    } on InvalidProtocolBufferException catch (error) {
      throw EngineException('$_path sent an unreadable reply: $error');
    }
    if (decoded.hasAccepted()) _watch(command, decoded.accepted.operationId);
    if (command.hasRefreshStatus() && decoded.hasSnapshot()) {
      // Only operations accepted before the question was asked are judged.
      for (final operation in watched) {
        if (decoded.snapshot.activeOperation == operation) {
          _gone.remove(operation);
        } else {
          _gone.putIfAbsent(operation, () => _readsAfterGone);
        }
      }
    }
    return decoded;
  }

  @override
  Future<void> close() {
    _closed = true;
    return _events.close();
  }

  static bool _startsOperation(Command command) =>
      command.hasApply() ||
      command.hasRemove() ||
      command.hasStart() ||
      command.hasStop() ||
      command.hasSetSystemDns() ||
      command.hasClearLog() ||
      command.hasFixDiscord() ||
      command.hasDiagnose();

  void _watch(Command command, String operation) {
    // Cancel and Answer refer to an operation that is already watched.
    if (!_startsOperation(command)) return;
    if (_closed || _ended.contains(operation)) return;
    _running.add(operation);
    if (!_polling) _poll();
  }

  // The engine keeps events until they are read, so nothing is lost between the
  // Accepted reply and the first read.
  Future<void> _poll() async {
    _polling = true;
    try {
      while (_running.isNotEmpty && !_closed) {
        for (final bytes in await _drain(_path)) {
          if (_closed) return;
          final event = Event.fromBuffer(bytes);
          if (event.hasFinished() ||
              event.hasFailed() ||
              event.hasConfirmed()) {
            _ended.add(event.operationId);
            _running.remove(event.operationId);
          }
          _events.add(event);
        }
        for (final operation in _gone.keys.toList()) {
          final left = _gone[operation]! - 1;
          _gone[operation] = left;
          if (left <= 0 || !_running.contains(operation)) {
            _running.remove(operation);
            _gone.remove(operation);
          }
        }
        if (_running.isNotEmpty) await Future<void>.delayed(_pollEvery);
      }
    } on Exception catch (error) {
      // Events can no longer be read, so the outcome is unknown.
      _running.clear();
      _gone.clear();
      if (!_closed) _events.addError(EngineException('$error'));
    } finally {
      _polling = false;
    }
  }
}

// Top level, so the closure cannot capture the client, which is not sendable.
Future<Uint8List> _invokeInIsolate(String path, Uint8List request) =>
    Isolate.run(() => _invoke(path, request));

// Every event waiting now. The call never blocks.
Future<List<Uint8List>> _drainInIsolate(String path) => Isolate.run(() {
  final library = _open(path);
  final next = library
      .lookupFunction<
        Int32 Function(Pointer<Pointer<Uint8>>, Pointer<Size>),
        int Function(Pointer<Pointer<Uint8>>, Pointer<Size>)
      >('vk_next_event');
  final free = _free(library);
  return using((arena) {
    final events = <Uint8List>[];
    final out = arena<Pointer<Uint8>>();
    final length = arena<Size>();
    while (true) {
      final status = next(out, length);
      if (status != 0) {
        throw EngineException('vk_next_event failed with status $status');
      }
      if (out.value == nullptr) return events;
      events.add(Uint8List.fromList(out.value.asTypedList(length.value)));
      free(out.value, length.value);
    }
  });
});

DynamicLibrary _open(String path) {
  if (!File(path).existsSync()) throw EngineException('$path is missing');
  try {
    return DynamicLibrary.open(path);
  } on ArgumentError catch (error) {
    throw EngineException('$path cannot be used: ${error.message}');
  }
}

void Function(Pointer<Uint8>, int) _free(DynamicLibrary library) =>
    library.lookupFunction<
      Void Function(Pointer<Uint8>, Size),
      void Function(Pointer<Uint8>, int)
    >('vk_free');

Uint8List _invoke(String path, Uint8List request) {
  final int Function(
    Pointer<Uint8>,
    int,
    Pointer<Pointer<Uint8>>,
    Pointer<Size>,
  )
  invoke;
  final void Function(Pointer<Uint8>, int) free;
  try {
    final library = _open(path);
    final version = library.lookupFunction<Uint32 Function(), int Function()>(
      'vk_abi_version',
    )();
    if (version != _abiVersion) {
      throw EngineException(
        '$path has ABI version $version, but this app needs $_abiVersion',
      );
    }
    invoke = library
        .lookupFunction<
          Int32 Function(
            Pointer<Uint8>,
            Size,
            Pointer<Pointer<Uint8>>,
            Pointer<Size>,
          ),
          int Function(
            Pointer<Uint8>,
            int,
            Pointer<Pointer<Uint8>>,
            Pointer<Size>,
          )
        >('vk_invoke');
    free = _free(library);
  } on ArgumentError catch (error) {
    // Not a library for this machine, or a symbol is missing.
    throw EngineException('$path cannot be used: ${error.message}');
  }

  return using((arena) {
    final input = arena<Uint8>(request.length);
    input.asTypedList(request.length).setAll(0, request);
    final out = arena<Pointer<Uint8>>();
    final length = arena<Size>();
    final status = invoke(input, request.length, out, length);
    if (status != 0) {
      throw EngineException('vk_invoke failed with status $status');
    }
    try {
      return Uint8List.fromList(out.value.asTypedList(length.value));
    } finally {
      free(out.value, length.value);
    }
  });
}
