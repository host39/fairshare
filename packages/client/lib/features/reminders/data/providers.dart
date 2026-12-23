import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'package:fairshare/core/mode.dart';
import 'package:fairshare/features/reminders/data/remote_reminders_repository.dart';
import 'package:fairshare/features/reminders/domain/reminder.dart';

/// Emailed reminders need a server; on this device people share a text.
final remindersRepositoryProvider = Provider<RemindersRepository>(
  (ref) => byMode(ref, remote: RemoteRemindersRepository.new),
);
