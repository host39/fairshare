import 'dart:async';
import 'dart:js_interop';
import 'dart:typed_data';

import 'package:web/web.dart';

/// `apps/web/web/vault_worker.js`, started with the first request. It answers
/// in the order it is asked.
final _worker = Worker('vault_worker.js'.toJS);

Future<void> _last = Future.value();

Future<Uint8List> send(Uint8List request) {
  final reply = Completer<Uint8List>();
  _last = _last.then((_) async {
    final done = Completer<void>();
    _worker.onmessage = (MessageEvent event) {
      reply.complete((event.data! as JSUint8Array).toDart);
      done.complete();
    }.toJS;
    _worker.onerror = (Event event) {
      reply.completeError(
        StateError('This browser could not start the encryption module.'),
      );
      done.complete();
    }.toJS;
    _worker.postMessage(request.toJS);
    await done.future;
  });
  return reply.future;
}

Uint8List sendNow(Uint8List request) =>
    throw UnsupportedError('The browser answers later.');
