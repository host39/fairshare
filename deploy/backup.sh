#!/bin/sh
# Backs up the database and the receipts into /backups every night, and once at the start.
#
# Each file gets its name only once it is complete, so a failed run never leaves a broken file that
# looks like a backup. Old ones are deleted only after a good run of the same kind, so a database
# that stays down does not age every good backup out.
umask 077
trap 'exit 0' TERM INT

# keep KIND TEMPORARY FINAL: names a finished backup and deletes those past BACKUP_KEEP_DAYS.
keep() {
	mv "$2" "$3"
	echo "backup.$1.saved file=$3"
	find /backups -maxdepth 1 -type f -name "$1-*" -mtime +"$BACKUP_KEEP_DAYS" -delete
}

while true; do
	stamp=$(date +%F-%H%M)
	database=/backups/database-$stamp.dump
	receipts=/backups/receipts-$stamp.tar.gz
	if pg_dump -h postgres -U fairshare -Fc -f "$database.tmp" fairshare; then
		keep database "$database.tmp" "$database"
	else
		rm -f "$database.tmp"
		echo "backup.database.failed file=$database" >&2
	fi
	if tar -czf "$receipts.tmp" -C /data .; then
		keep receipts "$receipts.tmp" "$receipts"
	else
		rm -f "$receipts.tmp"
		echo "backup.receipts.failed file=$receipts" >&2
	fi
	sleep 86400 &
	wait $!
done
