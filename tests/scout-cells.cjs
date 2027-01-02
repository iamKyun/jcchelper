'use strict';
// Identity, camera orientation and the upcoming pairing are independent
// annotations here. The live PC reader currently supplies none of them.
const assert=require('node:assert/strict');
const Cells=require('../ui/scout-cells');
const {db,sample,turn}=require('./rounds.cjs');
const raw=turn('buy').b.pieces.filter(p=>p[1]==null).map(([name,slot,star,x,y,confidence])=>
  ({name,slot,star,x,y,confidence,preview:'private',feature:['private']}));
const frame={width:2560,height:1440,match:true,round:'4-2',scout:true,pieces:raw,
  units:raw.map(p=>p.name),player:'private',rank:2,opponent:2,identityVerified:true};
const scope={session:1,round:frame.round,layout:Cells.layout(frame),atMs:1000};
const known={...scope,opponent:2,identityVerified:true,fieldCount:raw.length};
const check=(n=2,atMs=1400)=>{
  const evidence={...scope,atMs,source:'observed',opponent:n};
  return {...scope,atMs,pairing:{...evidence,confirmed:true},orientation:{...evidence,measured:true,flip:false,oddRight:true}};
};
const start=()=>{const cache=Cells.tracker();cache.reset(scope.session);return cache;};
const blocked=obs=>{assert.equal(obs.available,false);assert.deepEqual(obs.cells,[]);};
{
  const a={...raw[0],x:319,y:512,star:2,confidence:95},b={...raw[1],x:368,y:317,star:3};
  const right=[{...a,x:709},{...b,x:604}];
  const pair=(pieces,extra={})=>Cells.screenPair(db,{...frame,pieces,...extra});
  for(const [width,height] of [[1280,720],[1920,1080],[2560,1440]]){
    const size={width,height};
    assert.equal(pair([a,b],size),'画面左侧有三星约里克和两星凯尔');
    assert.equal(pair(right,size),'画面右侧有三星约里克和两星凯尔');
    assert.equal(pair([a,right[1]],size),'');
    assert.equal(pair([a,b,{...right[0],name:raw[2].name},{...right[1],name:raw[3].name}],size),'');
    assert.equal(pair([a,{...b,x:b.x+24}],size),'');
    assert.equal(pair([a,b,{...a,name:'',x:a.x+1}],size),'');
  }
  for(const patch of [{slot:0},{slot:undefined},{x:486},{x:360,y:380,star:1},{x:400,y:251},{x:450,y:512},
    {star:1},{star:0},{star:4},{star:'2'},{confidence:94},{confidence:101},{confidence:96.5},
    {name:a.name},{name:''},{name:'not-in-season'}])assert.equal(pair([a,{...b,...patch}]),'',JSON.stringify(patch));
  assert.equal(pair([a,b,{...a,x:709}]),'','a duplicate identity has no single confirmed side');
  assert.equal(pair([{...a,x:a.x-20},b,{...a,name:'',x:a.x-25}]),'','a moving bar may overlap a projected bar');
  const forms=require('../src-tauri/season-rules.json')[19].exclusiveForms[0];
  const season={set:19,heroes:forms};
  const conflict={...frame,units:forms.map(h=>h.id),pieces:[a,b].map((p,i)=>({...p,name:forms[i].id}))};
  assert.equal(Cells.screenPair(season,conflict),'');
  assert.equal(start().observe(season,conflict,scope),null,'mutually exclusive forms cannot confirm a sighting');
  assert.equal(pair([a,{...b,confidence:92}]),'','two consecutive weak labels never imply a side');
  assert.equal(pair([a,{...b,confidence:92}]),'');
  for(const patch of [{width:1280},{width:960,height:540},{round:'4-8'},{choices:['1']},{units:[a.name]},
    {scout:false},{match:false},{manual:true},{replay:true},{fromPaste:true},{lineupPage:'read'},{preview:true},
    {source:'replay'},{source:'observed'},{held:true},{roundHeld:true},{rolling:true},{combat:true},{obscured:true},
    {seasonMismatch:true},{draft:true},{finished:true}])assert.equal(pair([a,b],patch),'',JSON.stringify(patch));
  console.log('PASS • side note uses distinct current high-star field bars at 720p, 1080p and 1440p, never orientation or pairing');
}
{
  const tracker=start();
  const at=atMs=>({...scope,atMs});
  const a={...frame,pieces:[{...raw[0],confidence:86},...raw.slice(1)]};
  const b={...a,pieces:[a.pieces[0],...a.pieces.slice(2)]};
  const hasCarry=obs=>!!obs?.stars.some(p=>p.id===raw[0].name);
  assert.ok(!hasCarry(tracker.observe(db,a,at(1010))));
  assert.ok(!hasCarry(tracker.observe(db,b,at(1150))));
  assert.ok(!hasCarry(tracker.observe(db,a,at(1300))));
  assert.ok(hasCarry(tracker.observe(db,a,at(1450))));
  assert.ok(!hasCarry(tracker.observe(db,{...a,pieces:[...a.pieces,{...raw[1],name:''}]},at(1600))));
  assert.ok(!hasCarry(tracker.observe(db,a,at(1750))));
  blocked(tracker.read(check(2,1800)));
  console.log('PASS • same carry at same spot cannot join two different anonymous views');
}
{
  const cache=start();
  const moving={...frame,pieces:[{...raw[0],x:360,y:380}]};
  assert.deepEqual(cache.observe(db,moving,scope).stars,[{id:'4558',star:1}]);
  blocked(cache.read(check()));
  cache.clear();
  const uncertain={...frame,pieces:[{...raw[0],confidence:87}]};
  assert.ok(!cache.observe(db,uncertain,scope));
  assert.ok(!cache.observe(db,uncertain,scope),'a repeated frame is not a second capture');
  assert.ok(!cache.observe(db,{...uncertain,pieces:[{...uncertain.pieces[0],x:384}]},{...scope,atMs:1050}));
  assert.ok(!cache.observe(db,uncertain,{...scope,atMs:1100}));
  assert.ok(cache.observe(db,uncertain,{...scope,atMs:1150}));
  assert.deepEqual(cache.read({...scope,atMs:1200}).stars,[{id:'4558',star:1}]);
  const same={...known,fieldCount:undefined};
  for(const atMs of [1300,1400])cache.observe(db,frame,{...same,atMs});
  blocked(cache.read(check(2,1500)));
  assert.ok(!cache.read({...scope,atMs:6700}).stars.length);
  assert.ok(!cache.observe(db,uncertain,{...known,atMs:6800}));
  assert.ok(!cache.observe(db,uncertain,{...known,atMs:6900,opponent:4}));
  assert.ok(!cache.observe(db,uncertain,{...scope,atMs:7000}));
  console.log('PASS • uncertain labels require two matching observations, incomplete counts cannot establish a full board');
}
{
  const cache=start();
  const edge={...frame,pieces:[{...raw[0],x:raw[0].x+24},...raw.slice(1)]};
  for(const atMs of [1000,1100])cache.observe(db,edge,{...known,atMs});
  const read=cache.read(check());
  blocked(read);
  assert.ok(read.stars.some(p=>p.id===raw[0].name));
  for(const atMs of [1500,1600]){
    const weak={...edge,pieces:[{...edge.pieces[0],confidence:89},...raw.slice(1)]};
    const seen=cache.observe(db,weak,{...known,atMs});
    assert.ok(!seen?.stars.some(p=>p.id===raw[0].name));
  }
  assert.equal(Cells.steady(486,317+23,1280,720),false);
  assert.equal(Cells.steady(486,317+23,2560,1440),true);
  assert.equal(Cells.steady(486,317+24,2560,1440),false);
  console.log('PASS • a one-pixel margin protects cell evidence without dropping clear names and stars');
}
{
  const cache=start();
  for(const atMs of [1000,1100,1200])cache.observe(db,frame,{...scope,atMs});
  const local=cache.read(check().orientation);
  blocked(local);
  assert.equal(local.stars.length,raw.length);
  assert.equal(local.observed,frame.round);
  assert.doesNotMatch(JSON.stringify(local),/private|identity|rank|player|opponent|feature|preview|"x"|"y"/);
  blocked(cache.read(check()));
  const alternate={...frame,pieces:raw.map((p,i)=>i?{...p,slot:i}:p)};
  cache.observe(db,alternate,{...scope,atMs:1600});
  assert.deepEqual(cache.read({...scope,atMs:1700}).stars,[{id:'4558',star:1}]);
  console.log('PASS • anonymous looks keep single-board stars locally without exposing a player, raw pixels or cells');
}
{
  const cache=start();
  cache.observe(db,frame,known);
  blocked(cache.read(check()));
  cache.observe(db,frame,{...known,atMs:1300});
  const view=cache.read(check());
  assert.ok(view.available);
  const carry=v=>v.cells.find(c=>c.id==='4558');
  assert.equal(carry(view).col,Number(sample.heroes[0][3].split(',')[1]));
  carry(view).col=6;
  assert.equal(carry(cache.read(check())).col,7);
  const otherSide={...frame,pieces:raw.map((p,i)=>i?p:{...p,x:p.x-5*65})};
  cache.observe(db,otherSide,{...known,atMs:1500});
  blocked(cache.read(check(2,1510)));
  cache.observe(db,otherSide,{...known,atMs:1600});
  const moved=cache.read(check(2,1650));
  assert.equal(carry(moved).col,2);
  assert.equal(moved.cells.length,raw.length);
  for(const atMs of [1700,1800])cache.observe(db,frame,{...known,opponent:3,atMs});
  assert.equal(carry(cache.read(check(2,1900))).col,2);
  assert.equal(carry(cache.read(check(3,1900))).col,7);
  blocked(cache.read(check(7,1900)));
  cache.observe(db,otherSide,{...known,atMs:1910});
  blocked(cache.read(check(2,1920)));
  cache.observe(db,otherSide,{...known,atMs:1950});
  assert.equal(carry(cache.read(check(2,1970))).col,2);
  cache.observe(db,frame,{...scope,atMs:2000});
  blocked(cache.read(check(3,2050)));
  console.log('PASS • two measured frames are required, changing side withdraws the old position immediately');
}
{
  const settled=()=>{
    const cache=start();
    for(const atMs of [1000,1300])cache.observe(db,frame,{...known,atMs});
    return cache;
  };
  const valid=check();
  for(const patch of [{pairing:null},{orientation:null},{session:2},{layout:'1920x1080'},
    {atMs:6301},{manual:true},{source:'replay'},{source:'paste'},{roundHeld:true},{round:'4-3'},{round:'4-1'},{combat:true},{held:true},
    {pairing:{...valid.pairing,confirmed:false}},{pairing:{...valid.pairing,atMs:1200}},
    {orientation:{...valid.orientation,opponent:3}},{orientation:{...valid.orientation,measured:false}},
    {orientation:{...valid.orientation,source:'replay'}},{orientation:{...valid.orientation,flip:null}}])
    blocked(settled().read({...valid,...patch}));
  for(const patch of [{width:1920},{manual:true},{obscured:true},{fromPaste:true},{replay:true},{source:'replay'},{source:'paste'},
    {pieces:[{...raw[0],confidence:81},...raw.slice(1)]},{pieces:[{...raw[0],x:999},...raw.slice(1)]},
    {pieces:[...raw,{...raw[0],x:raw[0].x-1}]},{pieces:[...raw,{...raw[0],name:'',x:raw[0].x-1}]}]){
    const cache=settled();
    for(const atMs of [1700,1900])cache.observe(db,{...frame,...patch},{...known,atMs});
    blocked(cache.read(check(2,2000)));
  }
  const cache=settled();
  assert.equal(cache.reset(1),false);
  assert.ok(cache.reset(2));
  blocked(cache.read(valid));
  assert.equal(cache.read({...valid,session:2}).stars.length,0);
  console.log('PASS • unknown cells, expired pairing, ambiguous ownership, stale layout or match cannot authorize precision');
}
