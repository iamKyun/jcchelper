'use strict';
const assert=require('node:assert/strict');
const D=require('../ui/decision'),P=require('../ui/playbook');
const {turn,db}=require('./rounds.cjs');
const make=opts=>turn('pair',{shopComplete:true,...opts});
const compare=t=>D.comparison(D.candidate(t,db));

// Pin both trials to one real local plan, including the then-current reserve.
const initial=make(),opportunity=D.candidate(initial,db);
const compared=D.comparison(opportunity);
assert.match(compared.safe.title,/D 2 次.*约里克.*2 星/);
assert.match(compared.safe.detail,/54 金停.*4 金.*50 金.*空刷后升 9 留 50 金还差 8 金/);
assert.match(compared.win.title,/58 金.*不 D/);
assert.match(compared.win.detail,/升 9 留 50 金还差 4 金.*莫德凯撒.*7 五杀乐队/);
assert.match(compared.condition,/若先来约里克.*停 D.*若.*12 血.*重算/);
assert.deepEqual(D.comparison(JSON.parse(JSON.stringify(opportunity))),compared);
assert.doesNotMatch(JSON.stringify(compared),/已买|没买|已执行|没执行|已错过|已搜|未搜|已提醒/);
assert.deepEqual(compare(make({goal:'win'})),compared);
assert.deepEqual(compare(make({goal:'safe'})),compared);
const now=compare(make({gold:62}));
assert.match(now.win.title,/12 金升 9 级/);
assert.match(now.win.detail,/剩 50 金.*莫德凯撒.*7 五杀乐队/);
assert.match(now.condition,/莫德凯撒.*备战席/);
const odd=compare(make({gold:59}));
assert.match(odd.safe.detail,/55 金停.*51 金.*还差 7 金/);
assert.match(odd.win.detail,/还差 3 金/);
const invested=compare(make({gold:92,augments:['30009']}));
assert.match(invested.safe.detail,/84 金停.*80 金/);
assert.match(invested.win.detail,/剩 80 金/);

// A goal is not permission to invent a second choice. No historical text,
// lock id, subsequent rank or later state can change the stored alternatives.
assert.equal(compare(turn('level',{shopComplete:true})),null);
for(const patch of [
  {gold:88,augments:['30009']},{history:[{round:'5-1',hp:57}]},{shop:['4569']},
  {bench:[['4569',1,2]]},{shopComplete:false},{shopComplete:undefined},{timer:8},{timer:null},
  {hp:null},{gold:null},{xp:null},{combat:true},{previewOnly:true},{choices:['1']},{rolling:true},
  {roundHeld:true},{checkingInvestment:true},{round:'5-0'},{round:'5-8'},{traits:{五杀乐队:7}}
])assert.equal(compare(make(patch)),null,JSON.stringify(patch));
for(const change of [
  t=>{t.context={};},t=>{t.b.economy.levelHeld=true;},t=>{t.b.economy.xp=[72,76];},
  t=>{t.b.augments=['30009'];},t=>{t.b.tasks['4569']={ready:false};},
  t=>{t.b.pieces[1][5]=42;},t=>{t.b.pieces[1][2]=2;},t=>{t.b.pieces[1][0]='4559';},
  t=>{t.b.shop=['4569'];},t=>{t.b.traits['五杀乐队']=5;},t=>{t.play.money.tracks[0].price=1;},
  t=>{t.tempo.compare.options.reverse().pop();},t=>{t.tempo.compare.options.push(t.tempo.compare.options[2]);},
  t=>{t.tempo.compare.options[1].gap=1;},t=>{t.tempo.compare.options[2].left=50;},
  t=>{t.tempo.compare.options[2].star=3;},t=>{t.tempo.compare.options[2].cost=10;},
  t=>{t.tempo.compare.window.keep=58;},t=>{t.tempo.compare.options[0].left=99;},
  t=>{t.tempo.compare.options=null;},t=>{t.tempo.compare.options[2]=null;}
]){
  const t=make();change(t);assert.equal(compare(t),null,String(change));
}
const old={...opportunity};delete old.pair;
assert.equal(D.comparison(old),null);
assert.ok(D.describe(old));
for(const value of [undefined,null,{},'旧文本',{...opportunity,gold:888},{...opportunity,level:99},
  {...opportunity,max:3},{...opportunity,keep:-2},{...opportunity,round:'5-99'},
  {...opportunity,hero:'x'.repeat(20)},{...opportunity,trait:'<b>不可信</b>'},
  ...[{name:'<script>'},{name:'甲'.repeat(99)},{price:0},{safe:'hold'},{win:'roll'},{floor:-1},{v:2}]
    .map(p=>({...opportunity,pair:{...opportunity.pair,...p}}))
])assert.equal(D.comparison(value),null);
const withContext=make();
withContext.context={plans:P.planChoices(db,withContext),prompt:'NEVER_SEND',notes:'NEVER_SEND'};
withContext.play.tempo.compare.roll.stop='NEVER_SEND';
const log=D.tracker(),frame=i=>({at:1000*i,serial:i});
log.observe(turn('pair'),db,'same',frame(1));
assert.equal(D.comparison(log.snapshot()),null);
log.observe(withContext,db,'same',frame(2));
const review=log.snapshot();
assert.deepEqual(D.comparison(review),compared);
assert.doesNotMatch(JSON.stringify(review),/NEVER_SEND|context|options|pieces|formation|rivals|signature|token|scope/);
assert.ok(JSON.stringify(review.pair).length<120);
review.pair.name='外部修改';
assert.deepEqual(D.comparison(log.snapshot()),compared);
const token=log.token();
assert.ok(log.shown({token,round:'5-2',serial:2,kind:'roll',id:'4569',keep:56},2500));
log.observe(make({combat:true}),db,'same',frame(3));
assert.equal(log.snapshot().shownKeep,56);
assert.deepEqual(D.comparison(log.snapshot()),compared);
log.clear();
log.observe(withContext,db,'same',{...frame(4),roundHeld:true});
assert.equal(log.snapshot(),undefined);
assert.equal(log.token(),undefined);
console.log('PASS • 同局保前四与冲第一的可行预算、空刷代价、投资保留和改判条件，旧局与缺证据不补造对照');
