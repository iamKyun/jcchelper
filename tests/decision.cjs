'use strict';
const assert=require('node:assert/strict');
const D=require('../ui/decision.js');
const {turn,db,sample}=require('./rounds.cjs');

const own='5|goal|match';
const at=(t,traits={})=>({serial:t,at:1000*t,traits});
const d=D.tracker();
const base=turn('level');
d.observe(base,db,own,at(1));
const expected={serial:1,token:d.token(),kind:'level',level:9,id:'5557',cost:8,round:'6-1'};
assert.equal(d.snapshot().kind,'level');
assert.equal(d.snapshot().slot,4);
assert.equal(d.snapshot().count,7);
assert.equal(d.snapshot().upgraded,undefined);
for(const bad of [{id:'4558'},{cost:7},{round:'6-2'},{serial:0},{token:expected.token+1},{level:8},{kind:'deploy'}])
  assert.equal(d.shown({...expected,...bad},1010),false);
assert.ok(d.shown(expected,2100));
assert.equal(d.snapshot().shownSeconds,17);
assert.equal(d.shown(expected,2200),false);
assert.doesNotMatch(JSON.stringify(d.snapshot()),/serial|token|pieces|rivals|candidates|formation|match|prompt/);
const elevated=turn('level',{level:9,gold:40,bench:sample.rounds.level.bench,xp:[0,80]});
d.observe(elevated,db,own,at(3));
assert.ok(d.snapshot().upgraded);
assert.ok(!d.snapshot().deployed&&!d.snapshot().activated);
const deployed=turn('level',{level:9,gold:40,field:[...sample.rounds.level.field,['5557',1]],bench:[],xp:[0,80]});
d.observe(deployed,db,own,at(4));
assert.ok(d.snapshot().deployed&&d.snapshot().estimated&&!d.snapshot().activated);
d.observe(deployed,db,own,at(5,{'五杀乐队':7}));
assert.ok(d.snapshot().activated);
assert.match(D.describe(d.snapshot()).result,/已读到 7 五杀乐队/);
// A replay may estimate a breakpoint only from the matching season's rule.
// Confirming the unit on the field is independent of crossing that threshold.
function reviewTrait(set,name,numList){
  const catalogue={set,traits:[{name,numList}],heroes:db.heroes.map(h=>({
    ...h,traits:['4558','5557'].includes(h.id)?[name]:[]
  }))};
  const {tempo}=base.play,fill={...tempo.compare.fill,tier:{name,count:3}};
  const plan={...base,play:{...base.play,tempo:{...tempo,compare:{...tempo.compare,fill}}}};
  const log=D.tracker();
  log.observe(plan,catalogue,own,at(1));
  log.observe(deployed,catalogue,own,at(2));
  return log.snapshot();
}
assert.ok(reviewTrait(19,'K/DA','3|5').estimated);
const ordinary=reviewTrait(20,'K/DA','3|5');
assert.ok(ordinary.deployed&&!ordinary.estimated);
assert.equal(reviewTrait(19,'合奏','3|5'),undefined);
assert.ok(reviewTrait(20,'合奏','3|5').deployed);
for(const steps of ['3|2','3|3','1|3|','0|3','1.5|3'])assert.equal(reviewTrait(19,'测试',steps),undefined);
d.clear();
assert.equal(d.snapshot(),undefined);
for(const bad of [{shopComplete:false},{bench:[]},{timer:4},{combat:true},{choices:['1']},
  {hp:null},{xp:null},{levelHeld:true},{rolling:true}]){
  const plan=turn('level',bad);
  if(bad.levelHeld)plan.b.economy.levelHeld=true;
  d.observe(plan,db,own,at(6));
  assert.equal(d.snapshot(),undefined,JSON.stringify(bad));
}
d.observe(base,db,own,at(8));
const token=d.token();
d.interrupt();
assert.equal(d.shown({...expected,serial:8,token},8010),false);
d.observe(base,db,own,at(9));
d.observe(elevated,db,own+'2',at(10));
d.observe(deployed,db,own,at(11,{'五杀乐队':7}));
assert.ok(!d.snapshot().upgraded&&!d.snapshot().deployed&&!d.snapshot().activated);
d.clear();
d.observe(base,db,own,at(1));
d.observe(turn('level',{combat:true}),db,own,at(2));
assert.equal(d.snapshot().finalLevel,8);
assert.match(D.describe(d.snapshot()).result,/开战时 8 级/);
d.observe(deployed,db,own,at(3));
assert.ok(!d.snapshot().upgraded);
d.clear();
d.observe(turn('pair'),db,own,at(1));
assert.equal(d.snapshot().kind,'roll');
assert.equal(d.shown({serial:1,token:d.token(),round:'5-2',id:'4569',kind:'roll',keep:52},1350),false);
assert.ok(d.shown({serial:1,token:d.token(),round:'5-2',id:'4569',kind:'roll',keep:54},1550));
d.observe(base,db,own,at(2));
assert.equal(d.snapshot().round,'6-1');
d.observe(turn('level',{round:'6-2',level:9,gold:40}),db,own,at(3));
assert.equal(d.snapshot().upgraded,undefined);
d.clear();
d.observe(turn('pair'),db,own,at(1));
const receipt={serial:1,token:d.token(),round:'5-2',id:'4569',kind:'roll'};
assert.equal(d.shown({...receipt,keep:55},1300),false);
assert.equal(d.shown({...receipt,keep:58},1300),false);
assert.ok(d.shown({...receipt,keep:56},1300));
assert.equal(d.snapshot().keep,54);
assert.match(D.describe(d.snapshot()).display,/56 金停/);
assert.equal(D.describe({}),undefined);
require('./decision-compare.cjs');
console.log('PASS • 关键决策复盘分开核对预算、真实显示、升级、上场与羁绊，过期或跨局证据不回填');
