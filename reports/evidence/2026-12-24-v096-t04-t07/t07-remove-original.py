import sqlite3
c=sqlite3.connect('T:/ws/.autov/autov.db')
row=c.execute("select representation_id,asset_id,artifact_id,content_hash,purpose,representation_kind,media_type,created_at_ms from content_representations where asset_id=? and representation_kind='original'",('asset-28b8204a4f76dd3c7ea98eb2',)).fetchone()
print('removing',row)
assert row and row[5]=='original'
c.execute("delete from content_representations where representation_id=? and representation_kind='original'",(row[0],)); c.commit(); print('removed')