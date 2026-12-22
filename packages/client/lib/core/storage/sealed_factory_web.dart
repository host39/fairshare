import 'package:sembast/sembast_memory.dart';

/// A browser has nowhere to keep the key, so it keeps no copy either.
Future<Database> openSealed(String name, SembastCodec codec) =>
    newDatabaseFactoryMemory().openDatabase(name);

Future<void> deleteSealed(String name) async {}
