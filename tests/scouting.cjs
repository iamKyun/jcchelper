'use strict';
// All opponent numbers, teams and observations below are synthetic. An
// opponent number represents an independently matched, match-local token.
// It is neither a sidebar position nor a fingerprint of the observed team.
const assert=require('node:assert/strict');
const T=require('../ui/tempo');
const E=require('../ui/engine');
const P=require('../ui/playbook');

const heroes=['101','102','103'].map(id=>({id,name:'弈子'+id,price:2,traits:[]}));
const comp={compId:'501',name:'测试',sampleCount:120,avgPlacement:4.5,top4Rate:50,topRate:12,
  heroes:heroes.map(({id},i)=>({heroId:id,isCarry:!i,isCore:true})),traits:[],equips:[],conditions:[]};
const db={set:19,version:'19.2d',heroes,comps:[comp],items:[],traits:[]};
const frame={units:heroes.map(h=>h.id),pieces:heroes.map(({id},i)=>({
  name:id,x:580+i*65,y:500,confidence:97,star:i===0?2:1
}))};
const board=observed=>P.scout(db,frame,observed);
const empty={rivals:[],seen:null};
const start=()=>{
  const cache=T.scouting();
  assert.equal(cache.reset(1),true);
  return cache;
};

{
  const cache=start(),round='4-2';
  const auto={session:1,round};
  const partial=P.scout(db,{...frame,pieces:[frame.pieces[0],frame.pieces[1],frame.pieces[1],
    {...frame.pieces[2],confidence:81}]},round);
  assert.equal(cache.observe(partial,auto),true);
  const one={observed:round,units:['101']};
  assert.deepEqual(cache.read(round),{rivals:[],seen:one});
  for(const opponent of [undefined,null,0,8,'2',1.1,'nickname']){
    assert.equal(cache.observe({...partial,player:'private',rank:2,ocr:'private',screenshot:'private'},
      {...auto,opponent}),true);
    const {rivals,seen}=cache.read(round);
    assert.deepEqual(seen,one);
    assert.deepEqual(rivals,[]);
    assert.deepEqual(T.scouts(E,{round,rivals},{c:comp}),[]);
    assert.deepEqual(E.competition(comp,rivals,round),[]);
  }
  const changed={...partial,units:['102','103'],copies:{102:1}};
  assert.ok(cache.observe(changed,auto));
  assert.deepEqual(cache.read(round).seen,{observed:round,units:['102']});
  cache.read(round).seen.units.push('103');
  assert.deepEqual(cache.read(round).seen.units,['102']);
  const manual=[{id:comp.compId,units:[],method:'手动记录'}];
  assert.equal(E.competition(comp,manual,round).length,1);
  assert.equal(cache.observe(manual[0],auto),false);
  assert.deepEqual(cache.read(round).rivals,[]);
  assert.deepEqual(cache.read('5-2'),empty);
  assert.deepEqual(cache.read(round),empty);
  console.log('PASS • unassigned sightings stay local, positive-only and separate from manual slots');
}

{
  const cache=start(),first='3-7',round='4-1';
  const row={...board(first),nickname:'private',image:'private',opponent:99,token:'private',side:1};
  for(const opponent of [1,1,2])assert.ok(cache.observe(row,{round:first,opponent,session:1}));
  const original=cache.read(first);
  assert.equal(original.rivals.length,2);
  assert.equal(E.competition(comp,original.rivals,first).length,2);
  assert.equal(original.seen,null);
  assert.doesNotMatch(JSON.stringify(original),/private|nickname|image|opponent|token|side/);
  const snap=T.scouts(E,{round:first,rivals:original.rivals},{c:comp});
  assert.equal(snap.length,2);
  assert.deepEqual(snap[0],snap[1]);
  assert.equal(snap[0].overlap[0][1],3);
  assert.deepEqual(Object.keys(snap[0]).sort(),['field','known','overlap','round','strong']);
  row.copies['101']=27;
  original.rivals[0].units.push('999');
  original.rivals[0].copies['101']=27;
  assert.deepEqual(cache.read(first).rivals[0].units,['101','102','103']);
  assert.equal(cache.read(first).rivals[0].copies['101'],3);

  const switched={...board(round),id:'502',units:['104'],copies:{104:1},field:1,known:1,strong:0};
  assert.ok(cache.observe(switched,{session:1,round,opponent:1}));
  const result=cache.read(round);
  assert.equal(result.rivals.length,2);
  assert.deepEqual(result.rivals.map(r=>r.copies['101']),[undefined,3]);
  assert.equal(E.competition(comp,result.rivals,round).length,1);
  assert.equal(cache.observe(row,{session:1,round:first,opponent:1}),false);
  assert.equal(cache.read('4-4').rivals.length,2);
  assert.equal(T.scouts(E,{round:'4-4',rivals:cache.read('4-4').rivals},{c:comp}).length,1);
  assert.equal(cache.read('4-7').rivals.length,1);
  assert.deepEqual(cache.read('5-1'),empty);
  console.log('PASS • one token replaces its old board, identical teams on distinct tokens stay distinct');
}

{
  const cache=start(),round='4-2',row=board(round),info={session:1,round,opponent:1};
  for(const patch of [{observed:'4-1'},{observed:'4-3'},{observed:''},{observed:'4-8'},
    {inferred:false},{roundHeld:true},{replay:true},{manual:true},{fromPaste:true},
    {method:'截图推测 · 待核对'},{units:[]},{units:['unknown'],copies:{unknown:3}},
    {copies:{101:-1,102:28,103:1.5}},{copies:null},{copies:Object.create({101:1})},
    {units:['101'],copies:{102:3}}]){
    assert.equal(cache.observe({...row,...patch},info),false);
    assert.deepEqual(cache.read(round),empty);
  }
  assert.ok(cache.observe({...row,known:5,field:5,strong:5},info));
  assert.deepEqual(T.scouts(E,{round,rivals:cache.read(round).rivals},{c:comp}),[]);
  assert.ok(cache.observe(row,{session:1,round}));
  assert.ok(cache.reset(2));
  assert.equal(cache.reset(1),false);
  assert.equal(cache.observe(row,info),false);
  assert.deepEqual(cache.read(round),empty);
  assert.ok(cache.observe(row,{...info,session:2}));
  assert.equal(cache.read(round).rivals.length,1);
  console.log('PASS • stale frames, uncertain copies, preview sources and prior sessions cannot supply evidence');
}


const q={session:1,round:'4-2',target:1,opponent:2,card:'101',seconds:12,
  located:true,automatic:true,ownPlanning:true,clear:true,changesPlan:true};
{
  const cache=start();
  cache.read(q.round,q.target);
  for(const patch of [{automatic:false},{changesPlan:false},{ownPlanning:false},{seconds:11},
    {seconds:undefined},{seconds:'15'},{clear:false},{located:false},{opponent:null},{target:2},{replay:true},
    {card:'name'},{round:'4-3'},{session:2}])assert.equal(cache.displayed({...q,...patch}),false);
  for(let n=0;n<5;n++)assert.ok(cache.canAsk(q));
  assert.ok(cache.displayed(q));
  assert.equal(cache.displayed(q),false);
  assert.ok(cache.answer(board(q.round),q));
  assert.equal(cache.answer(board(q.round),q),false);
  cache.read('4-4');
  assert.equal(cache.canAsk({...q,round:'4-4',opponent:3}),false);
  cache.read('4-5');
  assert.equal(cache.canAsk({...q,round:'4-5'}),false);
  assert.ok(cache.displayed({...q,round:'4-5',opponent:3}));
  cache.read('5-1');
  assert.equal(cache.canAsk({...q,round:'5-1',opponent:4}),false);
  console.log('PASS • silent observation gate requires useful uninterrupted planning time and counts actual displays');
}

{
  for(const patch of [{opponent:1},{opponent:null},{target:2},{round:'4-3'},{round:''},
    {roundHeld:true},{fromPaste:true},{manual:true},{replay:true}]){
    const cache=start();
    cache.read(q.round,q.target);
    assert.ok(cache.displayed(q));
    assert.equal(cache.answer(board(q.round),{...q,...patch}),false);
    assert.equal(cache.answer(board(q.round),q),false);
  }
  for(const patch of [{units:['102']},{roundHeld:true},{fromPaste:true},{manual:true},{observed:''}]){
    const cache=start();
    cache.read(q.round,q.target);
    assert.ok(cache.displayed(q));
    assert.equal(cache.answer({...board(q.round),...patch},q),false);
    assert.equal(cache.answer(board(q.round),q),false);
  }
  for(const event of ['change','expiry','decline','mute']){
    const cache=start();
    cache.read(q.round,q.target);
    assert.ok(cache.displayed(q));
    if(event==='change')cache.read(q.round,2);
    else if(event==='expiry')cache.read('4-3');
    else cache.dismiss(1,event==='mute');
    assert.equal(cache.answer(board(q.round),q),false);
    cache.read('4-5',q.target);
    assert.equal(cache.canAsk({...q,round:'4-5'}),false);
    assert.equal(cache.canAsk({...q,round:'4-5',card:'102'}),event!=='mute');
    cache.reset(2);
    cache.read(q.round,q.target);
    assert.ok(cache.displayed({...q,session:2}));
    cache.dismiss(1,true);
    assert.equal(cache.answer(board(q.round),q),false);
    assert.ok(cache.answer(board(q.round),{...q,session:2}));
  }
  console.log('PASS • wrong board, unreadable card, elapsed round, target change or refusal all end a question');
}

{
  const Scout=require('../ui/scout'),{turn,db}=require('./rounds.cjs');
  const labels=Object.fromEntries(db.heroes.map(h=>[h.id,h]));
  const quiet=patch=>turn('buy',{shopComplete:true,shop:[],bench:[],gold:50,hp:69,timer:21,...patch});
  const options={live:true,enabled:true,seconds:12};
  const plan=quiet(),snapshot=JSON.stringify(plan);
  const candidate=Scout.proposed(plan,options);
  assert.equal(candidate.id,'4558');
  assert.equal(candidate.alt,'4569');
  assert.equal(candidate.ready,true);
  assert.equal(plan.hud.pace.kind,'wait');
  const unlocked={...plan,b:{...plan.b,lock:''}};
  assert.equal(Scout.proposed(unlocked,options),null);
  assert.ok(Scout.proposed(unlocked,{...options,fixed:true}));
  assert.ok(Scout.proposed({...unlocked,b:{...unlocked.b,main:plan.r.c.compId}},options));
  const cheap=quiet();
  const leader={...cheap.route.plan.lead,heroStarNum:3,price:2};
  cheap.route.plan.lead=leader;
  cheap.route.plan.focus=leader;
  cheap.route.plan.byId.get(leader.heroId).copies=3;
  cheap.b.pieces[0][2]=2;
  const chase=Scout.proposed(cheap,options);
  assert.match(Scout.text(chase,labels).title,/三星凯尔/);
  for(const star of [2,3]){
    const tracker=Scout.tracker();
    tracker.visible(tracker.update(chase).token);
    tracker.observe({observed:chase.round,atMs:1000,stars:[{id:chase.id,star}]});
    const read=tracker.update(chase,1050);
    assert.equal(read.star,star);
    assert.match(Scout.text(read,labels).title,star===3?/见到三星凯尔，先靠约里克过渡/:/见到两星凯尔，先按原计划/);
    assert.ok(tracker.active(read.token,6049));
    assert.equal(tracker.active(read.token,6050),false);
    assert.equal(tracker.update(chase,6050),null);
  }
  assert.match(Scout.text(candidate,labels).title,/两星凯尔/);
  assert.match(Scout.text(candidate,labels).title,/看对手后排/);
  assert.match(Scout.text(candidate,labels).detail,/先靠约里克过渡/);
  const long=Scout.text({...candidate,returned:true,star:2,ready:false},{
    [candidate.id]:{name:'测试弈子甲'},[candidate.alt]:{name:'测试弈子乙'}});
  assert.ok(long.title.length>18&&long.compact.length<=18);
  assert.match(long.compact,/对手两星测试弈子甲，先补测试弈子乙/);
  assert.match(long.detail,/先补测试弈子乙到两星/);
  for(const patch of [{manual:true},{priority:true},{enabled:false},{live:false},{seconds:11},
    {seconds:null},{seconds:91},{seconds:12.1}]){
    assert.equal(Scout.proposed(plan,{...options,...patch}),null);
  }
  for(const patch of [{hp:35},{gold:39},{hp:50,streak:-3},{gold:undefined},{shopComplete:false},
    {shop:['4558']},{shop:['4569']},{rolling:true},{draft:true},{combat:true},{round:'4-4'},
    {round:'2-3'},{round:''},{history:[{round:'4-1',hp:81}]},{bench:[['4558',1,2]]},
    {pieces:plan.b.pieces.slice(1)},{pieces:plan.b.pieces.slice(0,1)},
    {pieces:plan.b.pieces.map(([id,slot,star,x,y,confidence])=>[id,slot,star,x,y,id==='4558'?81:confidence])}]){
    assert.equal(Scout.proposed(quiet(patch),options),null,JSON.stringify(patch));
  }
  for(const patch of [{swap:{}},{choice:{}},{quest:{ready:false}},{play:{...plan.play,transfer:{}}},
    {play:{...plan.play,equip:'给装备'}},{play:{...plan.play,tempo:{roll:{stopped:true}}}},
    {b:{...plan.b,choices:['123']}},{b:{...plan.b,funds:{protect:80}}},{b:{...plan.b,funds:{checking:true}}}]){
    assert.equal(Scout.proposed({...plan,...patch},options),null);
  }
  const p={name:'4558',star:2,x:380,y:500,confidence:97,feature:[1,2,3],preview:'private'};
  const enemy={match:true,width:2560,height:1440,round:'4-2',scout:true,units:['4558'],pieces:[p],player:'private',rank:1};
  const cells=require('../ui/scout-cells').tracker();
  cells.reset(1);
  const see=f=>cells.observe(db,f,{session:1,layout:'2560x1440',round:enemy.round,atMs:123});
  const delayed=Scout.tracker();
  delayed.visible(delayed.update(candidate).token);
  delayed.observe(see(enemy));
  assert.equal(delayed.update(candidate,5200).star,0,'old observations cannot justify a change');
  for(const patch of [{scout:false},{match:false},{round:'4-3'},{roundHeld:true},{held:true},
    {fromPaste:true},{replay:true},{manual:true},{combat:true},{seasonMismatch:25},
    {units:[]},{pieces:[p,p]},{pieces:[{...p,name:'4569'}]},{pieces:[{...p,confidence:81}]},
    {pieces:[{...p,slot:2}]},{pieces:[{...p,star:0}]}]){
    const ask=Scout.tracker();
    const {token}=ask.update(candidate);
    assert.ok(ask.visible(token));
    ask.observe(see({...enemy,...patch}));
    const result=ask.update(candidate);
    assert.equal(result.star,0);
    assert.match(Scout.text(result,labels).title,/没看清凯尔/);
  }
  const ask=Scout.tracker();
  const hidden=ask.update(candidate);
  ask.observe(see(enemy));
  assert.equal(ask.visible(hidden.token),false);
  const prompt=ask.update(candidate);
  assert.ok(!prompt.returned&&ask.visible(prompt.token));
  assert.equal(ask.visible(prompt.token),false,'native and desktop share a single acknowledgement');
  for(let i=0;i<5;i++)ask.observe(see(enemy));
  const result=ask.update(Scout.proposed(plan,{...options,returning:ask.returning,seconds:7}),1500);
  assert.equal(Scout.proposed(plan,{...options,returning:ask.returning,seconds:4}),null);
  assert.ok(result.returned);
  assert.equal(result.star,2);
  assert.match(Scout.text(result,labels).title,/见到两星凯尔，先靠约里克过渡/);
  assert.doesNotMatch(JSON.stringify(result),/rank|private|preview|copies|feature|player/);
  assert.equal(ask.dismiss(prompt.token,true),false);
  assert.equal(ask.dismiss(result.token),true);
  assert.equal(ask.update(candidate),null);
  assert.equal(JSON.stringify(plan),snapshot,'no mutation of shopping, lineup lock or AI inputs');
  const another=(round,id='4569')=>({...candidate,key:round+id,round,id});
  assert.equal(ask.update(another('4-3')),null);
  assert.equal(ask.update(another('5-2','4558')),null,'an ignored card cannot recur after a stage change');
  const second=ask.update(another('5-2'));
  assert.ok(ask.visible(second.token));
  ask.clear();
  assert.equal(ask.update(another('6-2','4560')),null,'at most two shown questions per game');
  ask.reset();
  const first=ask.update(candidate);
  assert.ok(first.token!==prompt.token&&ask.dismiss(first.token,true));
  assert.equal(ask.update(another('5-2')),null);
  ask.reset();
  const muted=ask.update(candidate);
  ask.mute();
  assert.equal(ask.update(another('5-2')),null);
  assert.equal(ask.visible(muted.token),false);
  console.log('PASS • quiet live scouting, shared display budget, local positive-only result and game-long mute');
}
require('./scout-cells.cjs');
require('./scout-live.cjs');
require('./scout-position.cjs');
require('./scout-replay.cjs');
