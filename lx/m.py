import sys,collections
a,b=(open(f).read().split('\n') for f in sys.argv[1:3]); c=collections.Counter(); ex={}; n=collections.Counter()
for x,y in zip(a,b):
    k=x.split(' ')[0]; n[k]+=1
    if x!=y: c[k]+=1; ex.setdefault(k,(x,y.split(' ')[-1]))
print(len(a),len(b),'lines;',sum(c.values()),'differ')
for k,v in c.most_common(): print(' ',k,v,'of',n[k],ex[k])
