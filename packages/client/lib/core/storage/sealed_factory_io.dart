import 'package:path_provider/path_provider.dart';
import 'package:sembast/sembast_io.dart';

import 'package:splitspends/core/log.dart';
import 'package:splitspends/core/storage/local_db.dart';

Future<String> _path(String name) async =>
    '${(await getApplicationDocumentsDirectory()).path}/$name';

Future<Database> openSealed(String name, SembastCodec codec) async {
  final path = await _path(name);
  Future<Database> open() => databaseFactoryIo.openDatabase(
    path,
    version: schemaVersion,
    onVersionChanged: migrate,
    codec: codec,
  );
  try {
    return await open();
  } on DatabaseException catch (error) {
    if (error.code != DatabaseException.errInvalidCodec) rethrow;
    // Made with a key the account no longer uses.
    log('sealed.database.unreadable', error: error);
    await databaseFactoryIo.deleteDatabase(path);
    return open();
  }
}

Future<void> deleteSealed(String name) async =>
    databaseFactoryIo.deleteDatabase(await _path(name));
