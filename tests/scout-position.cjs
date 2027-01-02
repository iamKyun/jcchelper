'use strict';
// An offline bridge from the Frame wire format to the geometry experiment.
// Opponent tokens, pairing, orientation, equipment and exact on-field count
// are separate synthetic annotations. The UI never infers them from a frame.
const assert=require('node:assert/strict');
const Cells=require('../ui/scout-cells');
const {compare,stillCurrent}=require('../tools/position-study.cjs');
const piece=(id,row,col)=>({id:String(id),row,col,star:2,verified:true,items:[]});
const simple={own:{carry:'101',units:[piece(101,4,1),piece(102,1,1),piece(103,3,1)]},
  enemy:{carry:'201',units:[piece(201,4,7),piece(202,1,3)]},mover:'102',guards:['103']};
const match={round:'6-1',session:1};
const board=(team,size)=>{
  const pieces=team.units.map(({id:name,row,col,star})=>({
    name,x:500+(col-4)*(57+2*row)+(row%2?-14:14),y:252+row*65,star,confidence:89,
    slot:null,preview:'private',feature:[111,222]
  }));
  return {width:size,height:size*9/16,match:true,round:match.round,combat:false,scout:true,draft:false,
    finished:false,shop:[],choices:[],traits:{},items:[],economy:{},pc:true,
    units:pieces.map(p=>p.name),pieces};
};
function study(){
  const cache=Cells.tracker();
  cache.reset(match.session);
  let time=100;
  return function sample(set,options={}){
    const {own,enemy,mover,guards}=set;
    const {size=2560,owner=3,measured=true,verified=true,flip=false,twice=true,count=enemy.units.length}=options;
    const db={heroes:[...own.units,...enemy.units].map(p=>({id:p.id,name:'匿名弈子'+p.id}))};
    const f=board(enemy,size),layout=Cells.layout(f);
    const capture={...match,layout,identityVerified:verified,opponent:owner,fieldCount:count};
    for(let i=0;i<(twice?2:1);i++)cache.observe(db,f,{...capture,atMs:time+=100});
    const proof={...match,layout,source:'observed',opponent:owner,atMs:time+10};
    const pairing={...proof,confirmed:true},orientation={...proof,measured,flip,oddRight:true};
    const reading=cache.read({...match,layout,atMs:time+30,pairing,orientation});
    if(!reading.available)return null;
    assert.equal(reading.observed,f.round);
    assert.doesNotMatch(JSON.stringify(reading),/private|feature|preview|opponent|rank|player|capture/);
    // The simulator uses a positive layout revision. Derive it from a known
    // pair of synthetic viewport dimensions, never from a board fingerprint.
    const turn={...match,layout:size,source:'observed'};
    const ownAfter={...turn,atMs:time+20,verified:true,complete:true,count:own.units.length,...own};
    const inferred={...turn,atMs:reading.atMs,opponent:owner,identityVerified:verified,verified:true,
      count,complete:true,carry:enemy.carry,units:reading.cells.map(p=>({...p,verified:true,items:[]}))};
    return {...turn,phase:'own-planning',nowMs:time+30,maxAgeMs:500,seconds:10,requiredSeconds:6,
      pendingBuy:false,rolling:false,shopComplete:true,goal:options.goal||'approach',mover,guards,
      own:ownAfter,enemy:inferred,pairing:{...pairing,layout:size},orientation:{...orientation,layout:size},
      reserved:options.reserved||[]};
  };
}
{
  for(const size of [1280,1920,2560,3840]){
    const sample=study(),first=sample(simple,{size});
    const report=compare(first);
    assert.ok(report?.estimateOnly);
    assert.equal(report.original.direct,8);
    assert.ok(report.original.corridor.some(p=>p.id==='202'&&p.side==='enemy'));
    const other=structuredClone(simple);
    other.enemy.units[0].col=1;
    const shifted=sample(other,{size,twice:false});
    assert.equal(shifted,null);
    assert.equal(stillCurrent(report,shifted),false);
    const fresh=sample(other,{size,twice:false});
    const change=compare(fresh);
    assert.equal(change.original.direct,4);
    assert.equal(compare(sample(other,{size,flip:true})).original.direct,8);
    const old=compare(fresh);
    const guard=structuredClone(other);
    guard.enemy.units[1].col=7;
    const moved=sample(guard,{size});
    assert.equal(stillCurrent(old,moved),false);
    assert.deepEqual(moved.own.units,simple.own.units);
    assert.equal(compare(moved).original.direct,change.original.direct);
  }
  console.log('PASS • PC frame format, four viewport sizes, two-frame checks, mirrored camera and opponent movement');
}
{
  const sample=study(),scenario=structuredClone(simple);
  scenario.own.units[2].col=7;
  scenario.mover='103';
  const reserved=[2,3,4,5,6].map(col=>({row:3,col}));
  const protect=sample(scenario,{goal:'protect',reserved});
  const result=compare(protect);
  assert.ok(result.estimateOnly);
  assert.deepEqual(result.move?.to,{row:3,col:1});
  assert.deepEqual(result.original.protection.adjacent,[]);
  assert.deepEqual(result.options[0].protection.adjacent,['103']);
  const filled=structuredClone(protect);
  filled.own.units.push(piece(104,3,1));filled.own.count++;
  assert.equal(stillCurrent(result,filled),false);
  assert.equal(compare(filled).move,null);
  for(const patch of [{verified:false},{measured:false},{count:4},{owner:null},{owner:'1'}]){
    const context=sample(scenario,patch);
    assert.equal(context,null);
    assert.equal(stillCurrent(compare(protect),context),false);
  }
  for(const patch of [{scout:true},{finished:true},{lineupPage:'read'},{seasonMismatch:25},{obscured:true},
    {choices:['','','']},{rolling:true},{pendingSwap:true},{pendingBuy:true},{seconds:4},{seconds:null},
    {nowMs:protect.enemy.atMs+501},{pairing:{...protect.pairing,atMs:protect.enemy.atMs-1}},
    {orientation:{...protect.orientation,opponent:4}},{enemy:{...protect.enemy,held:true}},
    {own:{...protect.own,roundHeld:true}},{own:{...protect.own,source:'preview'}}]){
    const stale={...protect,...patch};
    assert.equal(compare(stale),null);
    const active=compare(protect);
    assert.equal(stillCurrent(active,stale),false);
    assert.equal(stillCurrent(active,protect),false);
  }
  console.log('PASS • guard restored or blocked, no result from anonymous layouts, expired context or interrupted preparations');
}
module.exports={study};
