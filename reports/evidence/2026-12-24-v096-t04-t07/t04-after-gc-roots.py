import sqlite3,json
raw=open('target/t04-after-gc-preview.json','rb').read()
try: g=json.loads(raw.decode('utf-8'))['content']
except UnicodeDecodeError: g=json.loads(raw.decode('utf-16'))['content']
c=sqlite3.connect('T:/ws/.autov/autov.db'); roots=set(g['root_hashes']); print('roots',len(roots))
cols=[r[1] for r in c.execute('pragma table_info(content_artifacts)')]; print('artifact cols',cols)
for r in c.execute('select * from content_artifacts'):
 d=dict(zip(cols,r))
 if d.get('content_hash') in roots: print('ROOT MATCH', {k:d.get(k) for k in d if k in ('artifact_id','kind','content_hash','media_type','revision_id','project_id')})
for t in ['delivery_export_receipts','delivery_acceptance_reports']:
 tcols=[r[1] for r in c.execute(f'pragma table_info({t})')]; print(t, 'count', c.execute(f'select count(*) from {t}').fetchone()[0])