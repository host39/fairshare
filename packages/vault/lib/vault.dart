/// RSAuth's key vault and record encryption, computed in Rust.
library;

import 'dart:convert';
import 'dart:typed_data';

import 'package:splitspends_vault/src/native.dart'
    if (dart.library.js_interop) 'package:splitspends_vault/src/browser.dart'
    as platform;

/// Why a request was refused, by the name the crate gives it, such as
/// `WrongSecret`, `Rollback` or `OtherKey`.
class VaultException implements Exception {
  const VaultException(this.name, this.message, {this.account});

  final String name;
  final String message;

  /// Whose key it is about.
  final String? account;

  @override
  String toString() => 'VaultException($name): $message';
}

/// What a request answers: JSON, and bytes for files.
typedef VaultReply = ({Object? value, Uint8List data});

/// Runs [name] from `packages/vault/src/lib.rs` away from the main thread:
/// unlocking takes about a second.
Future<VaultReply> askVault(
  String name,
  Object? input, {
  Uint8List? data,
}) async => _read(await platform.send(_write(name, input, data)));

/// [askVault] for the many small records of the on-device database. Not in
/// the browser, which keeps no such database.
VaultReply askVaultNow(String name, Object? input) =>
    _read(platform.sendNow(_write(name, input, null)));

Uint8List _write(String name, Object? input, Uint8List? data) {
  final json = utf8.encode(jsonEncode({'name': name, 'input': input}));
  final request = Uint8List(4 + json.length + (data?.length ?? 0));
  request.buffer.asByteData().setUint32(0, json.length, Endian.little);
  request.setAll(4, json);
  if (data != null) request.setAll(4 + json.length, data);
  return request;
}

VaultReply _read(Uint8List reply) {
  final length = ByteData.sublistView(reply).getUint32(0, Endian.little);
  final json = utf8.decode(Uint8List.sublistView(reply, 4, 4 + length));
  final answer = jsonDecode(json) as Map<String, Object?>;
  if (answer['error'] case final Map<String, Object?> error) {
    throw VaultException(
      error['name']! as String,
      error['message']! as String,
      account: error['account'] as String?,
    );
  }
  return (value: answer['ok'], data: Uint8List.sublistView(reply, 4 + length));
}
