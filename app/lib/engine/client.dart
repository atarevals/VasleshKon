import 'generated/v1.pb.dart';

abstract interface class EngineClient {
  /// Throws [EngineException] on transport loss. A later call reconnects.
  Future<Reply> send(Command command);

  /// A broadcast stream, or a new stream on each read once the last one is done.
  Stream<Event> get events;

  Future<void> close();
}

/// The connection to the engine was lost, so the outcome is unknown.
class EngineException implements Exception {
  const EngineException(this.message);

  final String message;

  @override
  String toString() => 'EngineException: $message';
}
