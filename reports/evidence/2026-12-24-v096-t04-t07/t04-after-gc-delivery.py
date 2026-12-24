import sqlite3,json
c=sqlite3.connect('T:/ws/.autov/autov.db')
for t in ['delivery_acceptance_reports','delivery_export_receipts']:
 cols=[r[1] for r in c.execute(f'pragma table_info({t})')]; print('===',t,cols,'count',c.execute(f'select count(*) from {t}').fetchone()[0])
 for r in c.execute(f'select * from {t} limit 2'):
  print(str(dict(zip(cols,r)))[:1200])