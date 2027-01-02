'use strict';
// Synthetic S19 decisions. The reference directory, if supplied on the CLI,
// contains an archived ui/ folder. Never read a player profile or contact AI.
const assert=require('node:assert/strict');
const path=require('node:path');
const sample=require('./rounds.json');
const baseline=require.main===module&&process.argv[2];
const ui=baseline?path.resolve(baseline,'ui'):path.resolve(__dirname,'../ui');
const E=require(path.join(ui,'engine')),P=require(path.join(ui,'playbook')),T=require(path.join(ui,'tempo'));
const heroes=sample.heroes.map(([id,name,price,position,traits])=>({id,name,price,position,traits}));
const comp={compId:'rounds',name:'合成棋盘',sampleCount:200,top4Rate:50,topRate:12,avgPlacement:4.5,
  heroes:heroes.slice(0,9).map(({id,name,price,position},i)=>({heroId:id,heroName:name,price,position,
    isCarry:i===0,isCore:i<3,isSubCarry:i===1})),
  traits:[{name:'五杀乐队',num:7}],conditions:[],augments:[],equips:[],steps:[]};
const db={set:sample.set,version:sample.version,heroes,comps:[comp],items:[],hex:{'20009':'投资+','30009':'投资++'},
  traits:Object.entries(sample.tiers).map(([name,numList])=>({name,numList}))};
function fieldPiece([id,star]){
  const [row,col]=heroes.find(h=>h.id===id).position.split(',').map(Number);
  return [id,null,star,500+(col-4)*(57+row*2)+(row%2?-14:14),252+row*65,98];
}
function turn(key,options={}){
  const {level,gold,hp,xp,timer,field,bench,shop=[],round,prior,history=[],pieces,...extra}={...sample.rounds[key],...options};
  const b={round,shop,goal:'balance',lock:comp.compId,traits:{},choices:[],tasks:{},rivals:[],items:[],augments:[],
    economy:{level,gold,hp,xp,timer},confirmed:['4558','5557'],pieces:pieces||[
      ...field.map(fieldPiece),...bench.map(([id,star,slot])=>[id,slot-1,star,261+59*(slot-1),650,98])],...extra};
  b.units=E.unique(b.pieces.map(p=>p[0]).filter(Boolean));
  b.funds=T.funds(db,b);
  const rows=E.rank(db,b),r=rows[0],review=E.transition(db,b,r),route=E.route(b,r,rows,history);
  const recruits=E.recruits(db,b,r,review,route);
  r.offer=E.shopOffer(recruits.filter(h=>b.shop.includes(h.heroId)&&(!E.benchFull(b)||h.merge)),gold,b.funds);
  const play=P.plan(db,b,r,rows,review,route,[],history,new Set(),null,recruits,prior);
  const hud=P.hudPlan(db,{b,r,play});
  return {b,r,rows,review,route,recruits,play,hud,tempo:play.tempo,pace:hud?.pace,timing:play.timing};
}
function regressions(){
  const strategy=require('../ui/strategy');
  for(const goal of ['balance','safe','win']){
    const level=turn('level',{goal});
    assert.equal(level.route.target,8);
    assert.deepEqual([level.pace.kind,level.pace.level,level.pace.now,level.pace.at,level.pace.fill],['level',9,true,48,'5557']);
    assert.deepEqual([level.tempo.upgrade.cost,level.tempo.upgrade.left,level.tempo.fill.slot],[8,40,3]);
    assert.match(level.tempo.fill.reason,/7五杀乐队/);
    assert.equal(level.play.transfer,null);
    assert.equal(P.deployCell(level.b,level.play,level.hud),undefined);
    const pair=turn('pair',{goal});
    if(goal==='win'){
      assert.deepEqual([pair.timing.max,pair.timing.level,pair.tempo.upgrade.gap,pair.tempo.upgrade.floor],[0,false,4,50]);
      assert.match(pair.play.immediate,/先不 D.*还差 4 金/);
      assert.equal(turn('pair',{goal,gold:62}).timing.level,true);
      assert.equal(turn('pair',{goal,history:[{round:'5-1',hp:57}]}).timing.id,'4569');
      assert.equal(turn('pair',{goal,bench:[['4569',1,2]]}).timing.id,'4569');
    }else{
      assert.deepEqual([pair.timing.id,pair.timing.max,pair.timing.keep],['4569',2,54]);
      assert.match(pair.tempo.alternative,/空刷后.*还差 8 金/);
    }
    for(const t of [level,pair]){
      const {options,chosen}=t.tempo.compare,before=JSON.stringify(t.tempo);
      assert.equal(strategy.choosePlan(goal,false,options.slice().reverse()),chosen);
      assert.equal(JSON.stringify(t.tempo),before);
      assert.equal(new Set(options.map(o=>o.key)).size,options.length);
    }
    const draw=turn('pair',{goal,shop:['','','4569','','4569']});
    assert.deepEqual([draw.tempo.purchase.left,draw.timing.max,draw.timing.level],[54,0,false]);
    const buy=turn('buy',{goal});
    assert.deepEqual([buy.r.offer.targets[0].heroId,buy.tempo.purchase.left,buy.timing.max],['4558',36,0]);
  }
  // A low-health field pair, one copy on each side. Buying the third
  // costs four. Neither a prior stop nor the investment floor can move.
  const hurt=opts=>turn('pair',{gold:12,hp:13,shopComplete:true,...opts});
  const startSearch=hurt();
  assert.deepEqual([startSearch.timing.max,startSearch.timing.keep,startSearch.timing.pair_reserve,
    startSearch.hud.pace.pairReserve,startSearch.route.floor],[3,6,'4558','4558',10]);
  assert.equal(startSearch.tempo.compare.upgrade.floor,10);
  assert.equal(startSearch.tempo.compare.upgrade.threshold,22);
  const reduced=P.selectPlan(db,startSearch,'roll','最多 D 1 次找约里克 · 10 金停');
  assert.equal(reduced.play.money.tracks[0].rolls,1);
  assert.equal(reduced.play.timing.pair_reserve,'4558');
  assert.equal(startSearch.play.money.tracks[0].rolls,3);
  assert.equal(hurt({prior:reduced.play.tempo.window,gold:10}).tempo.roll.stopped,true);
  let prior,previousChance=101;
  for(const [gold,remaining] of [[12,3],[10,2],[8,1],[6,0]]){
    const t=hurt({prior,gold}),first=t.play.money.tracks[0];
    assert.deepEqual([t.timing.max,t.timing.keep,first.id,first.rolls],[remaining,6,'4569',remaining]);
    assert.equal(t.timing.pair_reserve,gold>=10?'4558':undefined);
    assert.equal(t.hud.pace.kind,remaining?'roll':'done');
    if(remaining){
      assert.ok(+first.calc.finish>0&&+first.calc.finish<previousChance);
      previousChance=+first.calc.finish;
      assert.doesNotMatch(t.play.memory,/搜齐约里克约0%/);
    }else assert.equal(first.calc.finish,null);
    prior=t.tempo.window;
  }
  const lateDraw=hurt({prior,gold:6,shop:['4569']});
  assert.equal(lateDraw.timing.max,0);
  assert.equal(lateDraw.tempo.purchase.left,2);
  assert.equal(lateDraw.timing.pair_reserve,undefined);
  for(const goal of ['win','safe','balance']){
    for(let gold=9;gold<=20;gold++){
      const t=hurt({gold,goal});
      assert.equal(t.timing.max,gold===9?2:3);
      assert.equal(t.timing.keep,gold-2*t.timing.max);
      assert.ok(t.timing.keep>=4);
      assert.equal(t.timing.pair_reserve,gold>=10&&gold<20?'4558':undefined);
    }
  }
  const orig=startSearch.b.pieces;
  for(const change of [{previewOnly:true},{timer:8},{timer:null},{shopComplete:false},{shopComplete:undefined},
    {shop:['4558']},{shop:['4569']},{shop:['3563']},{shop:['invalid']},{augments:['30009']},
    {hp:36},{hp:null},{gold:null},{checkingInvestment:true},{traitFocus:'4569'},{round:'5-8'},
    {tasks:{'4569':{id:'4569',ready:false}}},{combat:true},{rolling:true},{draft:true},{choices:['30009']},
    {pieces:orig.map((p,i)=>i===1?[...p.slice(0,5),81]:p)},{pieces:orig.map((p,i)=>i===1?[p[0],6,...p.slice(2)]:p)},
    {pieces:orig.map((p,i)=>i===1?[p[0],p[1],2,...p.slice(3)]:p)},
    {pieces:[...orig,['4569',6,1,636,650,98]]},{pieces:orig.slice(1)}]){
    const t=hurt(change);
    assert.equal(t.timing.pair_reserve,undefined,JSON.stringify(change));
    assert.equal(t.hud?.pace?.pairReserve,undefined);
    if(t.b.economy.gold===12&&t.b.economy.hp>=1)assert.equal(t.timing.max,0,JSON.stringify(change));
  }
  const start=turn('level'),pieces=start.b.pieces;
  for(const change of [
    {bench:[]},{bench:[['5557',1,2],['5557',1,3]]},{bench:[['5557',null,4]]},
    {pieces:pieces.map((p,i)=>i===8?[...p.slice(0,5),81]:p)},
    {pieces:pieces.map((p,i)=>i===1?['',...p.slice(1)]:p)},
    {traits:{五杀乐队:7}},{tasks:{'5557':{id:'5557',ready:false}}},{timer:3},{gold:null},{xp:null},
    {xp:[76,76]},{bench:[],shop:['5557']},{augments:['30009']},{checkingInvestment:true},
    {shopComplete:false},{combat:true},{rolling:true},{draft:true},{choices:['30009']}]) {
    const t=turn('level',change);
    assert.equal(t.timing.level,false,JSON.stringify(change));
    assert.equal(t.tempo.fill,undefined,JSON.stringify(change));
    assert.equal(P.deployCell(t.b,t.play,t.hud),undefined);
  }
  const after=turn('level',{gold:40,level:9,xp:[0,80]});
  assert.deepEqual(P.deployCell(after.b,after.play,after.hud),{id:'5557',slot:4,star:1,row:3,col:5});
  assert.equal(after.pace,undefined);
  for(const change of [{pieces:[...pieces.slice(0,-1),['5557',7,1,650,650,99]]},
    {pieces:[...pieces,fieldPiece(['5557',1])]},{economy:{...after.b.economy,levelHeld:true}},
    {pieces:pieces.map((p,i)=>i===0?['4558',...fieldPiece(['5557',2]).slice(1)]:p)}]){
    assert.equal(P.deployCell({...after.b,...change},after.play,after.hud),undefined);
  }
  assert.equal(turn('early').play.transfer,null);
  assert.equal(turn('early',{level:5}).play.transfer.add,'3566');
  const burst=turn('pair',{goal:'safe'}).tempo.window;
  const next=opts=>turn('pair',{goal:'safe',prior:burst,...opts});
  assert.equal(next({gold:56}).timing.keep,54);
  assert.equal(next({gold:54}).tempo.roll.stopped,true);
  assert.equal(next({gold:54,shop:['','','4569','','4569']}).tempo.purchase.left,50);
  assert.equal(next({gold:56,shopComplete:false}).timing.max,0);
  const low=turn('buy',{timer:12,shop:[]});
  assert.deepEqual([low.timing.id,low.timing.max,low.timing.keep],['4558',3,34]);
  const merged=turn('buy',{timer:10,gold:36,shop:[],bench:[],prior:low.tempo.window,
    field:sample.rounds.buy.field.map(([id,n])=>[id,id==='4558'?2:n])});
  assert.notEqual(merged.timing.id,'4558');
  assert.ok(!merged.recruits.some(h=>h.heroId==='4558'));
  // Compare without authorizing any mark. Hold, level and roll must not
  // share a timing record or mutate the local plan during a preview.
  const offer=opts=>turn('pair',{goal:'win',shopComplete:true,...opts});
  const keep=offer(),more=offer({goal:'safe',gold:62});
  // The recap reads the immutable alternatives without changing the live
  // stop balance, pending fill or which plan a later tool can select.
  const decision=require('../ui/decision');
  for(const plan of [keep,more]){
    const snapshot=JSON.stringify(plan);
    const stored=decision.candidate(plan,db);
    assert.ok(decision.comparison(stored));
    for(const goal of ['safe','win']){
      const chosen=strategy.choosePlan(goal,plan.route.situation.danger,plan.tempo.compare.options);
      assert.equal(stored.pair[goal],chosen);
    }
    assert.equal(JSON.stringify(plan),snapshot);
  }
  assert.deepEqual(P.planChoices(db,keep).options.map(p=>p.key),['hold','level','roll']);
  assert.equal(P.planChoices(db,keep).chosen,'hold');
  assert.equal(P.planChoices(db,more).chosen,'roll');
  const before=JSON.stringify(keep.play.timing);
  const rolling=P.selectPlan(db,keep,'roll','最多 D 1 次找约里克 · 56 金停');
  assert.deepEqual(P.hudPlan(db,rolling).pace,{kind:'roll',id:'4569',max:1,keep:56,star:2});
  assert.equal(rolling.play.tempo.window.keep,56);
  assert.equal(offer({prior:rolling.play.tempo.window,gold:56}).tempo.roll.stopped,true);
  assert.equal(JSON.stringify(keep.play.timing),before);
  const upTitle='升到 9 级 · 约 12 金';
  const picked=P.selectPlan(db,more,'level',upTitle);
  assert.deepEqual([picked.play.timing.level,picked.play.timing.max,picked.play.tempo.fill.slot],[true,0,3]);
  assert.equal(P.hudPlan(db,picked,upTitle).pace.fill,'5557');
  assert.deepEqual(P.hudPlan(db,P.selectPlan(db,more,'hold','先留钱，不刷新')).pace,{kind:'hold'});
  for(const [action,title] of [['level',upTitle],['level','升到 9 级 · 约 4 金'],
    ['roll','最多 D 3 次找约里克 · 52 金停'],['roll','最多 D 1 次找约里克 · 54 金停'],
    ['roll','最多 D 1 次找凯尔 · 56 金停'],['hold',upTitle],['buy','拿下凯尔 · 4 金']])
    assert.equal(P.selectPlan(db,keep,action,title),undefined,title);
  for(const patch of [{timer:8},{timer:null},{shopComplete:false},{shop:['4569']},{rolling:true},
    {choices:['777']},{hp:null},{bench:[]},{combat:true},{xp:null},{augments:['30009']},
    {pieces:keep.b.pieces.map((p,i)=>!i?[...p.slice(0,-1),61]:p)}]){
    assert.equal(P.planChoices(db,offer(patch)),undefined,JSON.stringify(patch));
  }
  assert.equal(P.planChoices(db,{...keep,swap:{}}),undefined);
  console.log('PASS • 关键回合重放，升级补位、目标取舍、断网连 D、合星、预览与落点隔离');
}
if(baseline){
  for(const key of Object.keys(sample.rounds))for(const goal of ['balance','safe','win']){
    const t=turn(key,{goal});
    console.log(key,goal,t.play.immediate,t.tempo.budget,t.tempo.fill?.reason||'');
  }
}else if(require.main===module)regressions();
module.exports={turn,db,sample,regressions};
