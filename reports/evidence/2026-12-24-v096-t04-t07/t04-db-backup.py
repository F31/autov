import sqlite3
s=sqlite3.connect('T:/ws/.autov/autov.db'); d=sqlite3.connect('E:/projects/autov/target/t04-before-access-tests.db'); s.backup(d); d.close(); print('T04_DB_BACKUP_OK')