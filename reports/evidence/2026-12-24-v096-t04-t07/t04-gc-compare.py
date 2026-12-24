import json
for tag in ['before','after']:
 d=json.load(open(f'target/t04-gc-preview-{tag}.json',encoding='utf-16'))['content']
 print(tag,'root_hashes',len(d.get('root_hashes',[])),'cand_art',len(d.get('candidate_artifacts',[])),'cand_rep',len(d.get('candidate_representations',[])),'cand_blob',len(d.get('candidate_blobs',[])))
 hs=['cec48ba26959f7c76dd35d10603fee185612a4a29c8b4e433122f42cd117ec99','8f67a36976d2dee25080f21f7c188dfd49f7d41d3254fb8d95b3f4a8ae650fc9']
 for h in hs: print(' ',h[:12],'root',h in d.get('root_hashes',[]),'candidate_blob',h in d.get('candidate_blobs',[]))