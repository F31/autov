import sqlite3
src=sqlite3.connect('T:/ws/.autov/autov.db'); dst=sqlite3.connect('E:/projects/autov/target/t07-before-representation-removal.db'); src.backup(dst); dst.close(); print('backup ok')