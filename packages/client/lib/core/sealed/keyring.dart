import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'package:splitspends/core/auth/local_store.dart';
import 'package:splitspends/core/auth/session.dart';
import 'package:splitspends/core/models/json.dart';

/// What a device keeps about an encrypted account. The epoch and revision
/// are the highest it saw: a server that answers with older ones is refused.
class Kept {
  const Kept({
    this.keys,
    this.epoch = 0,
    this.revision = 0,
    this.encrypted = false,
  });

  /// The account's key, null while locked.
  final String? keys;

  /// Of the vault.
  final int epoch;

  /// Of the sharing key.
  final int revision;

  /// Set once the server confirmed the switch. From then on it cannot make
  /// this device take the account for a readable one.
  final bool encrypted;

  Kept copyWith({int? epoch, int? revision, bool? encrypted}) => Kept(
    keys: keys,
    epoch: epoch ?? this.epoch,
    revision: revision ?? this.revision,
    encrypted: encrypted ?? this.encrypted,
  );

  Kept get locked =>
      Kept(epoch: epoch, revision: revision, encrypted: encrypted);
}

/// Keeps keys in the platform's secret store on phones. A browser has none,
/// so there they last until the page closes.
class KeyRing {
  KeyRing(this._store, {this.persistent = !kIsWeb});

  final LocalStore _store;
  final bool persistent;
  final _keys = <String, String>{};

  Future<Kept?> read(String account) async {
    final raw = await _store.readVault(account);
    if (raw == null) return null;
    final json = jsonDecode(raw) as JsonMap;
    return Kept(
      keys: persistent ? json['keys'] as String? : _keys[account],
      epoch: json['epoch'] as int,
      revision: json['revision'] as int,
      encrypted: json['encrypted'] as bool,
    );
  }

  /// Null forgets that the account was ever encrypted.
  Future<void> write(String account, Kept? kept) async {
    final keys = kept?.keys;
    keys == null ? _keys.remove(account) : _keys[account] = keys;
    await _store.writeVault(
      account,
      kept == null
          ? null
          : jsonEncode({
              if (persistent) 'keys': ?keys,
              'epoch': kept.epoch,
              'revision': kept.revision,
              'encrypted': kept.encrypted,
            }),
    );
  }
}

final keyRingProvider = Provider<KeyRing>(
  (ref) => KeyRing(ref.watch(localStoreProvider)),
);
