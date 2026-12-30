import sys,random,importlib
g=importlib.import_module(sys.argv[1]); 
for s in sys.argv[2:]: open(f'h/{s}.rs','w').write(g.gen(random.Random(int(s))))
