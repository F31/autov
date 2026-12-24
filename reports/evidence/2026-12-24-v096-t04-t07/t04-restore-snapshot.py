import sqlite3
src=sqlite3.connect('E:/projects/autov/target/t04-before-access-tests.db')
dst=sqlite3.connect('T:/ws/.autov/autov.db')
src.backup(dst); dst.execute('PRAGMA wal_checkpoint(TRUNCATE)'); dst.close(); src.close(); print('T04_SNAPSHOT_RESTORED')