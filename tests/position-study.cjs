'use strict';
// This is an offline geometry check, not a combat simulation. All pairings,
// camera markers and tactical roles here are synthetic, including the layouts
// copied from an explicitly supplied local public season library.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const {compare,stillCurrent}=require('../tools/position-study.cjs');
const piece=(id,row,col)=>({id:String(id),row,col,star:2,items:[],verified:true});
const scope={round:'6-1',session:1,layout:3};
const observation={...scope,source:'observed',atMs:500};
const team=(carry,units,atMs=550)=>({...observation,atMs,verified:true,complete:true,
  count:units.length,carry,units});
const setup=()=>({
  ...scope,nowMs:600,maxAgeMs:500,phase:'own-planning',rolling:false,pendingBuy:false,shopComplete:true,
  seconds:10,requiredSeconds:6,pairing:{...observation,confirmed:true,opponent:2},
  orientation:{...observation,opponent:2,measured:true,flip:false,oddRight:true},
  own:team('101',[piece(101,4,1),piece(102,1,1),piece(103,3,1)]),
  enemy:{...team('201',[piece(201,4,7),piece(202,1,3)],500),opponent:2,identityVerified:true},
  goal:'approach',mover:'102',guards:['103'],reserved:[]
});
const skip=s=>assert.equal(compare(s),null);
const byId=(team,id)=>team.units.find(p=>p.id===id);
const at=(r,col)=>r.original.col===col?r.original:r.options.find(p=>p.col===col);

{
  const initial=setup();
  const before=structuredClone(initial);
  const result=compare(initial);
  assert.ok(result.estimateOnly);
  assert.deepEqual(initial,before);
  assert.ok(stillCurrent(result,structuredClone(initial)));
  assert.equal(stillCurrent({...result},initial),false);
  assert.equal(at(result,7).direct,4);
  assert.ok(at(result,1).direct>at(result,7).direct);
  assert.ok(at(result,7).improved);
  assert.ok(at(result,1).corridor.some(x=>x.side==='enemy'&&x.id==='202'));
  const other=setup();
  other.orientation.flip=true;
  assert.equal(at(compare(other),1).direct,4);
  assert.equal(stillCurrent(result,other),false);
  const shift=setup();
  shift.orientation.oddRight=false;
  assert.equal(stillCurrent(compare(initial),shift),false);
  assert.equal(stillCurrent(result,initial),false);
  assert.throws(()=>{result.options[0].col=1},TypeError);
  console.log('PASS • perspective, stagger and hex distances are explicit; no caller data is modified');
}

{
  const original=setup();
  for(const patch of [{session:2},{round:'6-2'},{round:''},{phase:'combat'},{manual:true},
    {preview:true},{fromPaste:true},{replay:true},{roundHeld:true},{held:true},{draft:true},
    {source:'replay'},{source:'paste'},{rolling:true},{pendingBuy:true},{shopComplete:false},{seconds:5},{seconds:null},{seconds:NaN},
    {requiredSeconds:0},{requiredSeconds:null},{mover:'999'},{mover:'101'},{guards:['101']},
    {layout:4},{nowMs:1001},{nowMs:499},{maxAgeMs:NaN},{maxAgeMs:null},
    {reserved:[{row:0,col:7}]},{goal:'guess'}]){
    const s={...setup(),...patch};
    skip(s);
    assert.equal(stillCurrent(compare(original),s),false);
  }
  for(const [name,patches] of Object.entries({
    pairing:[{opponent:1},{confirmed:false},{round:'5-7'},{session:2},{opponent:null},{manual:true}],
    orientation:[{flip:null},{measured:false},{round:'5-7'},{session:2},{oddRight:null},{opponent:1},{atMs:0}],
    enemy:[{identityVerified:false},{opponent:'2'},{opponent:0},{source:'paste'},{atMs:550},{atMs:551}]
  }))for(const patch of patches){
    const s=setup();
    Object.assign(s[name],patch);
    skip(s);
  }
  for(const label of ['own','enemy']){
    for(const patch of [{verified:false},{complete:false},{obscured:true},{preview:true},{roundHeld:true},
      {session:2},{count:13},{count:1},{round:'5-7'},{source:'manual'},{carry:null}]){
      const s=setup();
      Object.assign(s[label],patch);
      skip(s);
    }
    for(const patch of [{id:'unknown'},{id:null},{star:0},{star:4},{star:'2'},{items:null},
      {verified:false},{obscured:true},{row:0},{row:5},{col:8},{col:1.5}]){
      const s=setup();
      Object.assign(s[label].units[0],patch);
      skip(s);
    }
    const dup=setup();
    dup[label].units[0]={...dup[label].units[1],id:dup[label].carry};
    skip(dup);
  }
  console.log('PASS • incomplete sides, stale identity, unclear orientation and urgent shop actions reject the study');
}

{
  const s=setup();
  for(const col of [2,3,4,5,6])s.reserved.push({row:1,col});
  const out=compare(s);
  assert.deepEqual(out.move?.to,{row:1,col:7});
  assert.deepEqual(out.move?.from,{row:1,col:1});
  assert.equal(out.move.id,'102');
  assert.ok(stillCurrent(out,{...s,nowMs:1000,seconds:6}));
  const renewed=structuredClone(s);
  renewed.nowMs=1200;
  for(const part of [renewed.own,renewed.enemy,renewed.orientation,renewed.pairing])part.atMs=1100;
  renewed.own.atMs=1150;
  assert.ok(compare(renewed));
  assert.equal(stillCurrent(out,renewed),false);
  assert.throws(()=>{out.move.to.col=3},TypeError);
  assert.equal(out.options.length,1);
  assert.ok(out.options[0].open<out.original.open);
  for(const update of [
    t=>byId(t.enemy,'201').col=1,
    t=>byId(t.enemy,'202').col=7,
    t=>byId(t.own,'103').col=3,
    t=>byId(t.own,'101').items.push('7001'),
    t=>byId(t.enemy,'201').star=3,
    t=>t.guards.length=0,
    t=>t.reserved.push({row:1,col:7}),
    t=>{t.own.units.push(piece(105,1,7));t.own.count++},
    t=>{t.pairing.opponent=3;t.enemy.opponent=3;t.orientation.opponent=3},
    t=>{for(const part of [t,t.pairing,t.orientation,t.own,t.enemy])part.layout++}
  ]){
    const changed=structuredClone(s);
    update(changed);
    assert.equal(stillCurrent(compare(s),changed),false);
  }
  s.own.units.push(piece(105,1,7));s.own.count++;
  assert.equal(compare(s).move,null);
  assert.equal(compare(s).options.length,0);
  console.log('PASS • a single move uses an empty unreserved cell and expires on roster or board changes');
}


{
  const s=setup();
  s.goal='protect';s.mover='103';
  byId(s.own,'103').col=7;
  s.reserved=[2,3,4,5,6].map(col=>({row:3,col}));
  const result=compare(s);
  assert.deepEqual(result.original.protection.adjacent,[]);
  assert.deepEqual(at(result,1).protection.adjacent,['103']);
  assert.deepEqual(result.move.to,{row:3,col:1});
  const covered=setup();
  covered.mover='103';
  const guard=compare(covered);
  assert.deepEqual(guard.original.protection.adjacent,['103']);
  assert.equal(at(guard,7).improved,false);
  assert.deepEqual(guard.move.to,{row:3,col:2});
  assert.deepEqual(at(guard,2).protection.adjacent,['103']);
  covered.goal='protect';covered.mover='101';
  assert.equal(at(compare(covered),7).improved,false);
  console.log('PASS • a shorter line cannot justify losing a guard, while restoring cover can justify a move');
}

{
  const s=setup();
  byId(s.enemy,'201').col=4;
  byId(s.enemy,'202').col=1;
  const clear=compare(s);
  const blocked=structuredClone(s);
  for(let col=2;col<=7;col++)blocked.enemy.units.push(piece(210+col,1,col));
  blocked.enemy.count=blocked.enemy.units.length;
  const wall=compare(blocked);
  assert.ok(clear.original.open!=null);
  assert.equal(wall.original.open,null);
  assert.ok(wall.options.every(x=>x.open===null));
  assert.equal(wall.move,null);
  const gap=structuredClone(blocked);
  gap.enemy.units.pop();gap.enemy.count--;
  const through=compare(gap);
  assert.ok(through.original.open>through.original.direct);
  assert.ok(at(through,7).open<through.original.open);
  assert.equal(stillCurrent(wall,gap),false);
  console.log('PASS • a closed line, a real opening and an occupied detour produce different geometric estimates');
}

function season(path){
  const db=JSON.parse(fs.readFileSync(path,'utf8').replace(/^\uFEFF/,''));
  assert.equal(db.set,19);
  assert.equal(db.version,'19.2d');
  const {study}=require('./scout-position.cjs');
  // Public guide titles and lineup IDs differ across providers. Only use
  // validated S19 roles and nine distinct, explicitly positioned units.
  const find=(carry,fronts)=>{
    for(const c of db.comps){
      const roster=c.heroes.filter(h=>!h.heroType);
      if(roster.length!==9||!roster.every(h=>/^[1-4],[1-7]$/.test(h.position))||
        new Set(roster.map(h=>h.position)).size!==9||!roster.some(h=>h.heroId===carry&&h.isCarry))continue;
      const front=fronts.find(id=>roster.some(h=>h.heroId===id&&h.position.startsWith('1,')));
      if(front)return {name:c.name,front,carry,units:roster.map(h=>piece(h.heroId,...h.position.split(',').map(Number)))};
    }
    assert.fail('Missing positioned S19 guide for carry '+carry);
  };
  // Move a neighbor only if the column under test is occupied. These are
  // deliberately varied arrangements, not claims about actual play.
  function setCol(team,id,col){
    const unit=byId(team,id);
    const other=team.units.find(p=>p.row===unit.row&&p.col===col);
    if(other)other.col=unit.col;
    unit.col=col;
  }
  for(const [carry,fronts] of [['4557',['4562']],['5567',['5553']],['4564',['4560','5561']]]){
    const own=find(carry,fronts),enemy=find('4558',['4569']),sample=study(),name=own.name+' vs '+enemy.name;
    const arrangements=[];
    for(const [yorick,kayle] of [[3,7],[7,7],[7,1]]){
      setCol(enemy,enemy.front,yorick);
      setCol(enemy,enemy.carry,kayle);
      const current=sample({own,enemy,mover:own.front,guards:[]});
      const report=compare(current);
      assert.ok(report,name);
      if(arrangements.length)assert.equal(stillCurrent(arrangements.at(-1),current),false);
      arrangements.push(report);
    }
    const [middle,right,left]=arrangements;
    const cells=r=>[r.original,...r.options].map(x=>x.col);
    assert.deepEqual(cells(middle),cells(right));
    assert.deepEqual(cells(right),cells(left));
    assert.equal(middle.original.direct,right.original.direct);
    const blockers=r=>[r.original,...r.options].filter(x=>x.corridor.some(p=>
      p.side==='enemy'&&p.id===enemy.front)).map(x=>x.col).sort((a,b)=>a-b);
    assert.notDeepEqual(blockers(middle),blockers(right),name);
    assert.notDeepEqual(cells(right).map(c=>at(right,c).direct),cells(left).map(c=>at(left,c).direct));
    console.log('PASS • '+name+' · 约里克落在最短走线上对应的己方起列 '+
      JSON.stringify(blockers(middle))+' → '+JSON.stringify(blockers(right))+
      ' · 凯尔换边前后原位六边格距离 '+right.original.direct+' → '+left.original.direct);
  }
}
if(require.main===module&&process.argv[2])season(process.argv[2]);
