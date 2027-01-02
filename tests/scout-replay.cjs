'use strict';
// node tests/scout-replay.cjs <library.json> <masked replay directory> ...
// Sparse bar annotations have no ground-truth cells, full occupancy, owner
// or upcoming pairing. Report projection coverage only, never accuracy.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const P=require('../ui/playbook');
const Cells=require('../ui/scout-cells');
const totals=()=>({frames:0,bench:0,field:0,projected:0,ambiguous:0,stable:0,guarded:0,guardedNamedStar:0,rejectedReplays:0});
const scale=(n,size)=>Math.floor(n*1000/size);
const cell=(x,y,w,h)=>P.occupiedCells({pieces:[['',null,0,scale(x,w),scale(y,h)]]})[0]?.join(',');

function checkFrame(db,frame,width,height,t){
  const {labels,stars=[]}=frame;
  assert.ok(width>=1280&&width<=4096&&height>0&&Math.abs(width*9-height*16)<=height*16/100);
  assert.ok(Array.isArray(labels)&&labels.length&&Array.isArray(stars)&&(!stars.length||stars.length===labels.length));
  const bars=new Set(),cells=new Map(),pieces=[];
  t.frames++;
  for(const [i,[x,y,zone,id]] of labels.entries()){
    const star=stars.length?stars[i]:0;
    assert.ok(Number.isInteger(x)&&x>=0&&x<width&&Number.isInteger(y)&&y>=0&&y<height);
    assert.ok((zone==='f'||zone==='b')&&(id==='?'||db.heroes.some(h=>h.id===id)));
    assert.ok([0,1,2,3].includes(star)&&!bars.has(x+','+y));
    bars.add(x+','+y);
    if(zone==='b'){t.bench++;continue;}
    t.field++;
    pieces.push({x:scale(x,width),y:scale(y,height),slot:null,name:id==='?'?'':id,star});
    const key=cell(x,y,width,height);
    if(!key)continue;
    t.projected++;
    if(!cells.has(key))cells.set(key,[]);
    cells.get(key).push({x,y,id,star});
  }
  for(const [key,group] of cells){
    if(group.length>1){t.ambiguous+=group.length;continue;}
    const [{x,y,star,id}]=group;
    const stable=[[1,0],[-1,0],[0,1],[0,-1]].every(([dx,dy])=>cell(x+dx,y+dy,width,height)===key);
    if(stable)t.stable++;
    if(!Cells.steady(scale(x,width),scale(y,height),width,height))continue;
    assert.ok(stable);
    t.guarded++;
    if(star&&id!=='?')t.guardedNamedStar++;
  }
  // Synthetic live-looking flags test isolation. Never label a recorded
  // board as a verified opponent, or count omitted bars as empty cells.
  const cache=Cells.tracker(),round='4-2';
  cache.reset(1);
  const f={width,height,round,match:true,scout:true,pieces,units:pieces.map(p=>p.name)};
  const scope={session:1,round,layout:Cells.layout(f),atMs:1000};
  assert.equal(cache.observe(db,{...f,source:'replay'},scope),false);
  assert.equal(cache.observe(db,{...f,replay:true},{...scope,atMs:1200}),false);
  assert.equal(Cells.screenPair(db,{...f,replay:true}),'');
  const seen=cache.read({...scope,atMs:1300});
  assert.ok(!seen.available&&!seen.cells.length&&!seen.stars.length);
  t.rejectedReplays++;
}

// Only the PNG headers are read. No screenshots, names, file paths or
// recording metadata appear in the result.
function checkSet(db,dir,t){
  const local=name=>{
    assert.ok(/^[a-zA-Z0-9_.-]+$/.test(name));
    const file=fs.realpathSync(path.join(dir,name));
    assert.ok(path.dirname(file)===dir);
    return file;
  };
  const data=JSON.parse(fs.readFileSync(local('labels.json'),'utf8'));
  assert.ok(db.set===data.set&&data.frames.length>0);
  const files=new Set();
  for(const frame of data.frames){
    assert.ok(frame.file.endsWith('.png')&&!files.has(frame.file));
    files.add(frame.file);
    const buf=Buffer.alloc(24),fd=fs.openSync(local(frame.file),'r');
    try{assert.equal(fs.readSync(fd,buf,0,24,0),24);}finally{fs.closeSync(fd);}
    assert.ok(buf.subarray(0,16).equals(Buffer.from('89504e470d0a1a0a0000000d49484452','hex')));
    checkFrame(db,frame,buf.readUInt32BE(16),buf.readUInt32BE(20),t);
  }
}

if(require.main===module&&process.argv.length>2){
  const [library,...dirs]=process.argv.slice(2);
  assert.ok(dirs.length>0);
  const db=JSON.parse(fs.readFileSync(library,'utf8')),t=totals();
  const groups=new Set(dirs.map(dir=>fs.realpathSync(dir)));
  assert.equal(groups.size,dirs.length);
  for(const dir of groups)checkSet(db,dir,t);
  console.log(JSON.stringify({groups:groups.size,...t}));
}else{
  const t=totals(),db={heroes:[{id:'1'}]};
  const labels=[[933,343,'f','1'],[792,343,'f','?'],[793,343,'f','1'],[45,66,'f','?'],[700,800,'b','1']];
  checkFrame(db,{labels,stars:[2,0,1,0,3]},1920,1080,t);
  checkFrame(db,{labels:labels.slice(0,1)},1920,1080,t);
  assert.deepEqual(t,{frames:2,bench:1,field:5,projected:4,ambiguous:2,stable:2,guarded:2,guardedNamedStar:1,rejectedReplays:2});
  assert.throws(()=>checkFrame(db,{labels,stars:[1]},1920,1080,totals()));
  assert.throws(()=>checkFrame(db,{labels:[...labels,labels[0]]},1920,1080,totals()));
  console.log('PASS • sparse replay bars measure projection coverage only and never authorize scouting');
}
