import 'dart:ffi';
import 'dart:isolate';
import 'dart:typed_data';

@Native<Pointer<Uint8> Function(Size)>(symbol: 'fairshare_alloc', isLeaf: true)
external Pointer<Uint8> _alloc(int length);

@Native<Void Function(Pointer<Uint8>, Size)>(
  symbol: 'fairshare_free',
  isLeaf: true,
)
external void _free(Pointer<Uint8> memory, int length);

@Native<Pointer<Uint8> Function(Pointer<Uint8>, Size)>(symbol: 'fairshare_call')
external Pointer<Uint8> _call(Pointer<Uint8> memory, int length);

Future<Uint8List> send(Uint8List request) =>
    Isolate.run(() => sendNow(request));

Uint8List sendNow(Uint8List request) {
  final memory = _alloc(request.length);
  memory.asTypedList(request.length).setAll(0, request);
  final reply = _call(memory, request.length);
  _free(memory, request.length);
  final head = ByteData.sublistView(reply.asTypedList(4));
  final length = 4 + head.getUint32(0, Endian.little);
  final answer = Uint8List.fromList(
    Uint8List.sublistView(reply.asTypedList(length), 4),
  );
  _free(reply, length);
  return answer;
}
