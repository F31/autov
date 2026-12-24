import sqlite3
c=sqlite3.connect('T:/ws/.autov/autov.db')
assert c.execute("select count(*) from content_representations where representation_id='asset-28b8204a4f76dd3c7ea98eb2-original'").fetchone()[0]==0
c.execute("insert into content_representations (representation_id,asset_id,artifact_id,content_hash,purpose,representation_kind,media_type,created_at_ms) values (?,?,?,?,?,?,?,?)",('asset-28b8204a4f76dd3c7ea98eb2-original','asset-28b8204a4f76dd3c7ea98eb2',None,'cec48ba26959f7c76dd35d10603fee185612a4a29c8b4e433122f42cd117ec99','original','original','image/png',1798076971485))
c.commit(); print('restored original',c.execute("select representation_kind,content_hash from content_representations where asset_id=?",('asset-28b8204a4f76dd3c7ea98eb2',)).fetchall())