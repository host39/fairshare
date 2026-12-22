import 'dart:convert';
import 'dart:typed_data';

import 'package:sembast/sembast.dart';

import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/sealed/sync.dart';
import 'package:splitspends/core/storage/local_db.dart';
import 'package:splitspends/core/storage/local_ledger.dart';
import 'package:splitspends/features/expenses/domain/expense.dart';
import 'package:splitspends/features/receipts/domain/receipt.dart';
import 'package:splitspends/features/receipts/domain/receipts_repository.dart';

/// Receipts of an encrypted account. They wait on the device until the
/// expense they belong to is sent, because its group decides the key.
class SealedReceiptsRepository implements ReceiptsRepository {
  SealedReceiptsRepository(this._ledger, this._engine);

  static const _limit = 10 * 1024 * 1024;

  final LocalLedger _ledger;
  final Future<SealedSync> Function() _engine;

  @override
  Future<Receipt> upload(
    Uint8List bytes,
    String filename,
    String contentType,
  ) async {
    if (bytes.isEmpty || bytes.length > _limit) {
      throw const ApiError.validation('file', 'Receipts are limited to 10 MB.');
    }
    final id = _ledger.newId();
    await Stores.files.record(id).put(await _ledger.db, {
      'id': id,
      'bytes': base64Encode(bytes),
    });
    return Receipt(id: id, contentType: contentType, size: bytes.length);
  }

  @override
  Future<Uint8List> image(String id) async => (await _engine()).receipt(id);

  @override
  Future<ExpenseInput> draft(
    String text, {
    String? groupId,
    String? receiptId,
  }) async => throw const ApiError.needsServer(
    'The server cannot read an encrypted account, so it cannot draft '
    'expenses.',
  );
}
