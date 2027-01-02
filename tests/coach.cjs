'use strict';
const strict=require('node:assert/strict');
require('./roster-file.cjs');
require('./library.cjs');
require('./main-updates.cjs');
require('./poster-draft.cjs');
require('./lock-offer.cjs');
require('./team-choice.cjs');
require('./poster-photo.cjs');
require('./release-notes.cjs');
require('./season-book.cjs');
// Synthetic rows keep the regression independent of the season and personal game data.
const units=['2563','2567','2561','4559','7110','7130'];
const fixture=(id,name,heroes,trait)=>({
  compId:id,name,gameCode:'fixture-'+id,sampleCount:250,top4Rate:55,topRate:12,avgPlacement:4.2,
  traits:[{name:trait,num:4}],heroes:heroes.map((heroId,i)=>({heroId,heroName:'弈子'+heroId,isCarry:i===0,price:2})),
  steps:[{peopleNum:6,builds:[{sampleCount:70,heroes:heroes.map(heroBaseId=>({heroBaseId}))}]}],
  conditions:[],augments:[],equips:[]
});
const team=fixture('1','6护卫',units,'护卫');
team.equips=units.slice(0,2).map(heroId=>({heroId,equipId:'2017'}));
const other=fixture('2','测试阵容',['3211','3212'],'游侠');
other.conditions=[{value:'8888'}];
const db={
  comps:[team,other],items:[{id:'2017',synthesis1:'1003',synthesis2:'1004'}],
  hex:{2021:'经济',3093:'装备',20834:'战力',8888:'限定强化'},
  augments:[{id:'2021',descText:'额外金币'},{id:'3093',descText:'装备'},{id:'20834',descText:'获得护盾'}]
};
const E=require('../ui/engine');
require('./tempo.cjs');
require('./season-rules.cjs');
require('./rounds.cjs').regressions();
require('./opening.cjs');
require('./equipment.cjs');
require('./directions.cjs');
require('./outlook.cjs');
require('./decision.cjs');
require('./review-settlement.cjs');
require('./scouting.cjs');
require('./position-study.cjs');
{
  const T=require('../ui/tempo'),match={set:19,hex:{'20009':'投资+','30009':'投资++','1003':'花到上头','1713':'对冲基金'}};
  const frame={match:true,round:'2-1',streak:-4,augmentIcons:[['30009','20009']]};
  const state=T.tracker(),read=(fields={})=>state.observe(match,{...frame,...fields}),now=()=>state.values('2-1');
  read({choices:['30009','1003','1713']});
  strict.deepEqual(now().augments,[]);
  strict.equal(now().checkingInvestment,false);
  read();strict.equal(now().streak,null);strict.equal(now().checkingInvestment,true);
  strict.equal(E.shopOffer([{price:2}],50,T.funds(match,now())),null);
  read();strict.equal(now().streak,-4);
  strict.deepEqual(now().augments,['30009']);strict.equal(now().checkingInvestment,false);
  state.setStreak('2-1',3);strict.equal(now().streak,3);strict.equal(now().streakManual,true);
  state.setStreak();strict.equal(now().streak,-4);
  read({combat:true});strict.equal(now().streak,null);
  state.remove('30009');read();read();
  strict.deepEqual(now().augments,[]);strict.equal(now().investmentGroup,false);
  state.choose('30009');strict.equal(T.funds(match,now()).protect,80);
  strict.equal(T.funds({...match,set:18},now()).protect,0);
  for(const barrier of [{combat:true},{scout:true},{finished:true},{lineupPage:true},{match:false},{draft:true},{replay:true},{rolling:true},null]){
    const s=T.tracker();
    s.observe(match,frame);
    if(barrier)s.observe(match,{...frame,...barrier});else s.interrupt();
    s.observe(match,frame);
    strict.equal(s.values('2-1').investmentGroup,false);
    strict.equal(s.values('2-1').streak,null);
    s.observe(match,frame);
    strict.deepEqual(s.values('2-1').uncertainHex,[['20009','30009']]);
    strict.equal(T.funds(match,s.values('2-1')).protect,80);
    s.choose('20009');strict.deepEqual(s.values('2-1').uncertainHex,[]);
  }
  const boundary=T.tracker();
  boundary.observe(match,frame);
  boundary.observe(match,{...frame,round:'2-2'});
  strict.equal(boundary.values('2-2').investmentGroup,false);
  strict.equal(boundary.values('2-2').checkingInvestment,true);
  strict.equal(T.funds({...match,set:18},boundary.values('2-2')).checking,false);
  boundary.observe(match,{...frame,round:'2-2'});
  strict.equal(boundary.values('2-2').investmentGroup,true);
  const elapsed=T.tracker();
  elapsed.observe(match,{...frame,choices:['30009']});
  for(let i=0;i<2;i++)elapsed.observe(match,{...frame,round:'4-2'});
  strict.deepEqual(elapsed.values('4-2').augments,[]);
  strict.equal(elapsed.values('4-2').investmentGroup,true);
  const oldSlot=T.tracker();
  oldSlot.observe(match,frame);
  oldSlot.observe(match,{...frame,choices:['30009']});
  oldSlot.observe(match,frame);oldSlot.observe(match,frame);
  strict.deepEqual(oldSlot.values('2-1').augments,[]);
  const m=T.memory();
  const turn=round=>({b:{round,choices:[],economy:{level:5,gold:40,hp:79},streak:3,notes:'PRIVATE'},
    play:{timing:{},tempo:{checkpoint:{round:'2-5',mode:'push',level:6},fill:{id:'1558',name:'PRIVATE'}}}});
  m.start('a','2-3');m.observe(turn('2-3'));m.approved('hold');m.approved('PRIVATE');
  strict.deepEqual(m.previous(),[]);
  m.start('a','2-5');strict.equal(m.previous()[0].ai,'hold');
  strict.equal(m.previous()[0].fill,'1558');
  m.observe(turn('2-5'));
  m.start('a','2-4');strict.deepEqual(m.previous().map(t=>t.round),['2-3']);
  m.start('a','2-5');
  strict.ok(!JSON.stringify(m.previous()).includes('PRIVATE'));
  for(const r of ['2-5','2-6','2-7','3-1']){m.start('a',r);m.observe(turn(r));}
  strict.equal(m.previous().length,3);m.start('b','3-1');strict.deepEqual(m.previous(),[]);
  console.log('PASS • selected icons, first-frame protection, expired choices, interruption and structured turn memory');
}
{
  const F=require('../ui/formation');
  const cards=Object.fromEntries(Array.from({length:29},(_,n)=>[String(n),{id:String(n),name:'弈子'+n}]));
  const gear={'2017':{name:'测试装备'}};
  const fixed={row:1,col:4,stars:2,items:['2017']};
  const b=F.build(0,['0','1'],cards,'1',id=>id==='1'?fixed:null);
  const valid=board=>F.valid(board,0,cards,gear);
  strict.ok(valid(b));
  strict.equal(F.at(b,1,4).id,'1');
  const {row,col}=F.piece(b,'0');
  F.place(b,cards['1'],{row,col});
  strict.equal(F.at(b,1,4).id,'0');
  strict.deepEqual(F.at(b,row,col).items,['2017']);
  F.place(b,cards['2'],{row,col});
  strict.equal(b.carry,null);
  strict.equal(b.population,2);
  strict.deepEqual(F.at(b,row,col).items,[]);
  for(const id of Object.keys(cards))if(!F.piece(b,id))F.place(b,cards[id]);
  strict.equal(b.population,28);
  strict.ok(valid(b));
  for(const bad of [{row:5},{col:0},{stars:7},{id:'missing'},{name:'其他形态'},{items:['x']},{items:Array(4).fill('2017')},
    {row:b.slots[1].row,col:b.slots[1].col},{id:b.slots[1].id,name:b.slots[1].name}]){
    const changed=structuredClone(b);
    Object.assign(changed.slots[0],bad);
    strict.ok(!valid(changed));
  }
  strict.ok(!valid({...b,carry:'missing'}));
  strict.ok(!valid({...b,index:1}));
  strict.ok(!valid({...b,population:5}));
  const full=E.customTeam('',b.slots.map(p=>p.name).join(' '),{heroes:Object.values(cards).map(h=>({...h,traits:[]}))},true);
  strict.equal(full.team.heroes.length,28);
  console.log('PASS • phase formation coordinates, swap, capacity, gear and carry validation');
}
{
  const P=require('../ui/playbook'),F=require('../ui/formation');
  const list=['open','mid','late','front','old','other','reserve'];
  const cards=list.map((id,i)=>({id,name:'弈子'+i,traits:[],price:1}));
  const lib={set:19,version:'19.2d',heroes:cards,items:[{id:'i',name:'装备',type:'成型装备'}],traits:[]};
  const notes={'前期过渡':'先留小卡','中期运营':'私人运营内容','后期运营':'前排换位'};
  const boards=F.proposal({notes,boards:['open','mid','late'].map((carry,index)=>({
    index,level:[1,4,7][index],carry,slots:[[carry,4,1+index,2,['i']],['front',1,2+index,1,[]]]
  }))},Object.fromEntries(cards.map(h=>[h.id,h])),{i:lib.items[0]});
  const c={...fixture('imported','个人阵容',['late','front'],'守卫'),steps:[],imported:true,
    equips:[{heroId:'late',equipId:'i'}],archive:{boards,set:19,notes}};
  c.heroes[1].position='2,3';
  const r={c,gears:[]};
  const b={economy:{level:4,gold:3},tasks:{},units:['open','front','old','other','mid'],shop:[],choices:[],
    items:['i'],traits:{},rivals:[],pieces:[['open',null,1,1,1,97],['front',null,1,4,2,97],['old',null,1,6,2,93],
      ['other',null,1,7,2,94],['mid',0,2,3,4,94]]};
  const stage=(level,extra={})=>E.transition(lib,{...b,economy:{...b.economy,level},...extra},r);
  const active=stage(4);
  strict.equal(stage(3).carry,'open');strict.equal(stage(7).carry,'late');
  strict.equal(stage(null),null);strict.equal(active.note,notes['中期运营']);
  strict.ok(!JSON.stringify(active.planned).includes('私人'));
  strict.deepEqual(active.ids,['mid','front']);strict.deepEqual(active.nextIds,['late']);
  const swap=P.swaps(lib,b,r,active,[],[]).best;
  strict.equal(swap.id,'mid');strict.ok(!active.ids.includes(swap.off));
  strict.equal(P.swaps(lib,{...b,combat:true},r,active,[],[]).best,undefined);
  strict.equal(P.swaps(lib,{...b,pieces:b.pieces.map(p=>p[0]==='mid'?[...p.slice(0,5),5]:p)},r,active,[],[]).best,undefined);
  const setup=P.positioning(lib,b,r,active,swap);
  strict.equal(setup.positions.find(p=>p.id==='front').row,1);
  strict.deepEqual(setup.positions.find(p=>p.carry),{id:'mid',row:4,col:2,carry:true});
  const on={...b,pieces:[['mid',null,2,2,3,95]],units:['mid']};
  const loan=P.equipment(lib,on,r,active).assigned[0];
  strict.equal(loan.temp,'mid');strict.equal(loan.heroId,'late');
  strict.ok(!P.equipment(lib,{...on,items:[]},r,active).assigned.length);
  const empty={...b,units:[],pieces:[],shop:['mid']};
  const early=stage(4,empty),get=E.recruits(lib,empty,r,early);
  strict.equal(get[0].heroId,'mid');strict.ok(!early.have.length);
  strict.ok(!P.swaps(lib,empty,r,early,[],[]).best);
  const locked=stage(4,{tasks:{mid:{ready:false}}});
  strict.ok(!locked.ids.includes('mid'));strict.equal(locked.carry,null);
  const advice=P.transitionPlan(lib,b,r,active,null,[],{target:8});
  strict.deepEqual(advice.returnTo.ids,['late']);strict.match(advice.swap,/7 级/);
  strict.equal(stage(1).ids.length,1);
  console.log('PASS • phase selection, handoff, planned positioning, verified swaps, next stage and private notes');
}
{
  const M=require('../ui/mains');
  const alt={...fixture('3','普通备选',['3211','3456'],'游侠'),pickRate:14};
  const own={...team,imported:true,compId:'mine-a',sampleCount:0,archive:{carry:units[0]}};
  const rare={...other,conditions:[{type:'hex',value:'8888'}]};
  const data={...db,comps:[team,rare,alt]};
  const b={units:['3211','3212'],traits:{},items:[],economy:{hp:32,gold:9},shop:[],choices:['8888'],augments:[]};
  const choose=(list,more={},fixed='',lock=null)=>M.decide(data,{...b,...more},list,fixed,lock).rows.map(r=>r.c.compId);
  strict.deepEqual(choose([own]),['mine-a']);
  strict.deepEqual(choose([own,alt]),['3','mine-a']);
  strict.deepEqual(choose([own,alt],{augments:['8888']}),['2','3','mine-a']);
  strict.deepEqual(choose([own,alt],{augments:['8888']},own.compId),['mine-a']);
  strict.deepEqual(choose([own,alt],{},own.compId,team),['1']);
  strict.deepEqual(choose([]),['3','1']);
  strict.deepEqual(choose([rare]),['3','1']);
  strict.deepEqual(choose([rare],{augments:['8888']}),['2']);
  const same={...team,compId:'5'};
  strict.equal(M.decide(data,b,[team,same],'',null,'',c=>c===same?.10:0).rows[0].c,same);
  strict.equal(M.decide(data,b,[team,same],'',null,'5').rows[0].c,same);
  strict.equal(M.decide(data,b,[same,team]).rows[0].c,same);
  console.log('PASS • main-only choices, confirmed exclusive augments, fallback, fixed team, memory, match override and priority order');
}
{
  const P=require('../ui/playbook');
  const data={...db,traits:[],heroes:team.heroes.map(h=>({id:h.heroId,name:h.heroName}))};
  const [id,other]=units;
  const b={round:'4-2',choices:[],economy:{},shop:[],units:[id,other],items:['2017'],
    pieces:[[id,null,2,340,500,96],[other,null,1,400,500,94]]};
  const play={layout:{positions:[{id,row:4,col:1},{id:other,row:4,col:2}]},tempo:{},
    gear:{assigned:[{heroId:id,receiver:id,equipId:'2017',type:'owned'}]}};
  const turn={b,play,r:{c:team}};
  const goal={kind:'position',id,row:4,col:6};
  const item={kind:'equip',id,item:'2017'};
  strict.deepEqual(P.checkedMark(data,turn,goal),goal);
  strict.deepEqual(P.checkedMark(data,turn,item),item);
  for(const invalid of [{col:8},{row:1},{col:2},{id:'missing'}])strict.ok(!P.checkedMark(data,turn,{...goal,...invalid}));
  b.pieces.push(['',null,1,644,512,0]);
  strict.ok(!P.checkedMark(data,turn,goal));
  b.pieces.pop();
  b.items=[];
  strict.ok(!P.checkedMark(data,turn,item));
  for(const change of [{draft:true},{combat:true},{rolling:true},{choices:['2021']},{round:''}])
    strict.deepEqual(P.boardMarks(data,{...turn,b:{...b,...change}}),[]);
  b.pieces[0][5]=70;
  strict.ok(!P.checkedMark(data,turn,goal));
  b.pieces[0]=[id,1,2,320,630,99];
  const hex={...data,hex:{30186:'飞升',30665:'四喜临门',30811:'飞升'}};
  const offered={...turn,b:{...b,choices:['30665','','30186']}};
  const choice={kind:'augment',id:'30186',slot:3};
  strict.deepEqual(P.boardMarks(hex,offered),[{kind:'augment',id:'30665',slot:1},choice]);
  strict.deepEqual(P.checkedMark(hex,offered,choice),choice);
  for(const bad of [{slot:2},{slot:'3'},{label:'飞升'},{x:309},{kind:'position'}])
    strict.ok(!P.checkedMark(hex,offered,{...choice,...bad}));
  for(const choices of [['','','30186'],['30186','','30665'],['30665','30811','30186'],['30186','30665']])
    strict.ok(!P.checkedMark(hex,{...offered,b:{...b,choices}},choice));
  const keep={kind:'bench',id};
  play.move={bench:[{id,slot:1,flag:'保留'}]};
  strict.deepEqual(P.checkedMark(data,turn,keep),keep);
  for(const flag of ['上场','可卖','解锁',''])
    strict.ok(!P.checkedMark(data,{...turn,play:{...play,move:{bench:[{id,slot:1,flag}]}}},keep));
  strict.ok(!P.checkedMark(data,turn,{...keep,slot:2}));
  strict.ok(!P.checkedMark(data,{...turn,context:{plans:[{}]}},keep));
  strict.ok(!P.checkedMark(data,{...turn,context:{timing:{pair_reserve:id}}},keep));
  strict.ok(!P.checkedMark(data,{...turn,quest:{ready:false}},keep));
  strict.ok(!P.checkedMark(data,{...turn,b:{...b,pieces:[...b.pieces,[id,2,1,400,600,95]]}},keep));
  play.transfer={add:id,remove:other,slot:1};
  strict.ok(!P.checkedMark(data,turn,keep));
  const change={kind:'deploy',id,off:other};
  strict.deepEqual(P.checkedMark(data,turn,change),change);
  strict.ok(!P.checkedMark(data,turn,{...change,off:''}));
  strict.ok(!P.checkedMark(data,turn,goal));
  // The compact offer shows three names. Any of the five verified current
  // choices must still be addressable by the tool, including the last slot.
  const shelf=team.heroes.slice(0,5),shop=shelf.map(h=>h.heroId);
  const store={...b,shop,units:[],pieces:[],economy:{level:7,gold:10}};
  const pick={b:store,play:{...play,transfer:null},r:{c:team,offer:E.shopOffer(shelf,10)},
    recruits:shelf,context:{buyable:shop}};
  const last={kind:'shop',id:shop[4]};
  strict.equal(pick.r.offer.targets.length,3);
  strict.deepEqual(P.checkedMark(data,pick,last),last);
  store.pieces=Array.from({length:9},(_,i)=>['',i,1,253+i*59,650,0]);
  const ranked=()=>E.rank(data,store).find(r=>r.c.compId===team.compId);
  strict.ok(E.benchFull(store)&&!ranked().offer&&!P.checkedMark(data,pick,last));
  store.units=[last.id];
  for(const i of [1,6])store.pieces[i]=[last.id,i,1,253+i*59,650,96];
  strict.equal(ranked().offer.targets[0].merge,2);
  strict.deepEqual(P.checkedMark(data,pick,last),last);
  store.pieces[6][1]=1;
  strict.ok(!ranked().offer&&!P.checkedMark(data,pick,last));
  console.log('PASS • AI board targets, gear and approved swaps expire on stale or untrusted evidence');
}
{
  const rows=[{...team,pickRate:2},{...other,gameCode:null,pickRate:3,sampleCount:50},
    {...team,compId:'3',pickRate:9,sampleCount:49},{...other,compId:'4',pickRate:2}];
  const ids=pool=>E.leaderboard(pool).rows.map(r=>r.c.compId);
  strict.deepEqual(ids({...db,comps:rows}),['2','1','4']);
  strict.deepEqual(ids({...db,comps:rows,rankMinSample:49}),['3','2','1','4']);
  strict.equal(E.rank({...db,comps:rows},{}).length,4);
  const M=require('../ui/mains');
  const ordinary={...team,kind:'guide',sampleCount:null,pickRate:1.04};
  const second={...ordinary,compId:'5',pickRate:.97};
  const gated={...ordinary,compId:'6',pickRate:1.25,conditions:[{type:'hex',value:'8888'}]};
  const conditional={...team,kind:'roster',compId:'roster-'+'1'.repeat(64),sampleCount:250,pickRate:.04,top4Rate:89};
  const guideDb={...db,provider:'datatft',comps:[ordinary,second,gated,conditional]};
  strict.deepEqual(ids(guideDb),['6','1','5']);
  strict.deepEqual(M.decide(guideDb,{},[]).rows.map(r=>r.c.compId),['1','5']);
  strict.equal(M.decide(guideDb,{augments:['8888']},[]).rows[0].c.compId,'6');
  strict.deepEqual(M.decide(guideDb,{},[conditional]).rows.map(r=>r.c.compId),[conditional.compId]);
  strict.deepEqual(E.rank(guideDb,{}).map(r=>r.c.compId),['1','5','6',conditional.compId]);
  strict.equal(E.rank(guideDb,{},{sort:'sample'})[0].c,conditional);
  const neutral=E.rank({...db,comps:[ordinary]},{}).at(0);
  strict.equal(neutral.score,.5);
  strict.equal(E.profile({...ordinary,steps:[],opening:[{heroId:'1234',position:'1,1'}]}).stages.length,0);
  strict.equal(E.shopCost(86,7,{protect:80}),null);
  strict.equal(E.shopCost(87,7,{protect:80}).left,80);
}
{
  const payload='MTIzNDU2Nzg5MDEyMzQ1Njc4OTAxMjM0NTY3ODkw';
  const code='【阵容码】#6护卫#'+payload;
  const a={...team,gameCode:code},lib={comps:[a],heroes:[
    {id:'1',name:'甲',price:2,traits:['护卫'],deploy:true},
    {id:'2',name:'乙',price:1,traits:['护卫'],aliases:['beta']}]};
  for(const raw of [payload,code,'分享 〖阵容码〗##'+payload+' 试试',code.replace('6护卫','别的标题')]){
    strict.equal(E.resolveCode(raw,lib).team,a);
  }
  for(const raw of ['空白',code+' '+code,code+'#【阵容码】',payload.toLowerCase(),code.slice(0,-36)]){
    strict.ok(E.resolveCode(raw,lib).error);
  }
  strict.ok(E.resolveCode(code,{comps:[a,a]}).error);
  strict.equal(E.resolveCode(code,{comps:[]}).code,code);
  const wrapped='来自群聊 【阵容码】 ＃6护\r\n卫＃\n'+payload.slice(0,19)+'\n'+payload.slice(19,39)+'\n'+payload.slice(-1)+'\n快去试试';
  const other=code.replace(payload,btoa('9'.repeat(30)));
  strict.equal(E.resolveCode(wrapped,lib).team,a);
  strict.equal(E.resolveCode(wrapped,{comps:[]}).code,code);
  strict.deepEqual(E.splitShares(wrapped+'\n'+other),[code,other]);
  strict.equal(E.resolveCode(other,lib).code,other);
  strict.deepEqual(E.splitShares(wrapped+'\n〖阵容码〗 #截断'),[]);
  strict.deepEqual(E.splitShares(wrapped.repeat(9)),[]);
  strict.ok(E.resolveCode(code.slice(0,-1),lib).error);
  strict.ok(E.resolveCode(code+'A',lib).error);
  strict.ok(E.resolveCode(other.replace('#6护卫#','#6护卫#\u200b'),lib).code);
  const custom=E.customTeam(code,'甲，Beta',lib).team;
  strict.equal(custom.heroes[0].isCarry,true);
  strict.equal(custom.traits[0].num,2);
  strict.equal(E.rank(lib,{lock:'imported'},{target:custom})[0].c,custom);
  strict.equal(E.rank(lib,{},{target:custom}).length,1);
  strict.equal(lib.comps.length,1);
  for(const wrong of ['甲 甲','乙','未知 甲'])strict.ok(E.customTeam(code,wrong,lib).error);
  const variants={heroes:[
    {id:'5550',name:'阿卡丽·K/DA',price:5,baseName:'阿卡丽',formLabels:['KDA阿卡丽','阿卡丽（K/DA）'],traits:['K/DA'],aliases:['AKL']},
    {id:'5551',name:'阿卡丽·真实伤害',price:5,baseName:'阿卡丽',formLabels:['真实伤害阿卡丽'],traits:['真实伤害'],aliases:['AKL']},
    {id:'1',name:'甲',price:1,traits:[]}]};
  for(const [text,id] of [['kda阿卡丽','5550'],['阿卡丽（K/DA）','5550'],['真实伤害阿卡丽','5551']])
    strict.equal(E.customTeam(code,text+' 甲',variants).team.heroes[0].heroId,id);
  for(const text of ['阿卡丽','AKL','5费阿卡丽','4费KDA阿卡丽'])strict.ok(E.customTeam(code,text+' 甲',variants).error);
  strict.match(E.customTeam(code,'阿卡丽 甲',variants).error,/K\/DA.*真实伤害/);
}
const offerCards=[{heroName:'甲',price:4},{heroName:'乙',price:2}];
strict.equal(E.shopOffer([],0),null);
strict.equal(E.shopOffer(offerCards,0).focus,'乙还差 2 金');
strict.equal(E.shopOffer(offerCards,null).title,'商店来牌');
strict.deepEqual(E.shopOffer(offerCards,3).targets,[offerCards[1]]);
strict.equal(E.shopOffer(offerCards,4).focus,'先拿 甲');
strict.match(E.shopOffer(offerCards,52).detail,/剩 48 金，少 1 金利息/);
strict.match(E.shopOffer(offerCards,54).detail,/剩 50 金，利息不变/);
{
  const P=require('../ui/playbook');
  const id=units[1],front=[id,null,1,280,390,96],reserve=[id,2,1,450,715,92];
  const b={units:[id],shop:[id,id,units[0]],pieces:[front,reserve],economy:{level:6,hp:77,gold:74,xp:[0,48]}};
  const pair=pieces=>E.mergeStar({...b,pieces},id);
  strict.equal(pair([front]),0);
  strict.equal(pair([front,[...front]]),0);
  strict.equal(pair([reserve,[id,2,1,455,715,96]]),0);
  strict.equal(pair([front,[id,2,1,450,715,81]]),0);
  strict.equal(pair([front,[id,2,null,450,715,99]]),0);
  strict.equal(E.mergeStar({...b,units:[]},id),0);
  strict.equal(pair([front,reserve]),2);
  strict.equal(pair([front,reserve,[id,0,2,135,715,93],[id,1,2,300,715,95]]),3);
  const r=E.rank(db,b).find(x=>x.c===team);
  const cards=E.recruits(db,b,r,null).filter(h=>b.shop.includes(h.heroId));
  strict.equal(cards[0].heroId,id);
  strict.equal(r.offer.targets[0].heroId,id);
  strict.equal(r.offer.targets.length,2);
  strict.match(r.offer.focus,/合 2 星/);
  strict.equal(E.shopOffer(cards,1).budget,undefined);
  strict.equal(E.shopCost(null,2),null);
  strict.deepEqual(E.priceFilters([7,2,5,7,4,1,0,'3',15,16,-1,1.5].map(price=>({price}))),[0,1,2,4,5,7,15]);
  strict.deepEqual(E.priceFilters([]),[0]);
  strict.equal(E.shopCost(86,7,{protect:80}),null);
  strict.equal(E.shopCost(87,7,{protect:80}).left,80);
  strict.deepEqual(E.shopCost(52,4),{gold:52,price:4,left:48,before:5,after:4,loss:1});
  const route={cost:48,target:9,floor:50,rolls:10};
  const advice=offer=>P.operatingAdvice(b,route,null,null,{rolls:10},offer);
  const a=['',0,2,135,715,0],z=['',1,2,300,715,0],unread=[front,reserve,a,z];
  const partial={...b,pieces:unread};
  strict.equal(E.mergeStar(partial,id),0);
  strict.deepEqual(E.unnamedStars(partial),[2,2]);
  strict.deepEqual(E.mergeInfo(partial,id),{merge:0,mergePending:true});
  strict.equal(pair([front,reserve,a]),2);
  strict.equal(pair([front,reserve,[id,0,2,135,715,93],z]),0);
  strict.equal(pair([front,reserve,a,['',1,1,300,715,0]]),2);
  strict.equal(pair([front,reserve,a,['',1,null,300,715,0]]),0);
  strict.equal(pair([front,reserve,[...a.slice(0,2),3,135,715,0],z]),2);
  strict.equal(E.mergeInfo({...partial,pieces:[front,a,z]},id),null);
  strict.equal(E.mergeInfo({...partial,pieces:[front,[...front],a,z]},id),null);
  const mixed=E.rank(db,partial).find(x=>x.c===team);
  const plan=E.recruits(db,partial,mixed,null);
  strict.ok(E.hasMerge(plan[0])&&plan[0].mergePending);
  strict.match(mixed.offer.focus,/可合星，买后核对/);
  strict.doesNotMatch(mixed.offer.focus,/[23两三] ?星/);
  strict.equal(advice(mixed.offer).purchase.left,72);
  strict.match(advice(mixed.offer).next,/最终星级/);
  strict.match(advice(mixed.offer).action,/可合星，暂不 D/);
  strict.equal(E.shopOffer([plan[0]],81,{protect:80}),null);
  strict.equal(E.shopOffer([plan[0]],0).budget,undefined);
  const full={...partial,pieces:[...unread,...Array.from({length:6},(_,i)=>['',i+3,1,400,715,0])]};
  strict.ok(E.benchFull(full));
  strict.ok(E.rank(db,full).find(x=>x.c===team).offer.targets.every(h=>h.heroId===id));
  const single={...full,pieces:full.pieces.slice(1)};
  strict.ok(!E.rank(db,single).find(x=>x.c===team).offer);
  strict.equal(advice().upgrade.gap,24);
  strict.equal(advice(r.offer).upgrade.gap,26);
  strict.equal(advice(E.shopOffer(offerCards,74)).upgrade.gap,28);
  strict.equal(advice(r.offer).purchase.left,72);
  strict.equal(P.levelBudget(b.economy,{...route,cost:null},r.offer.budget),null);
  strict.match(P.operatingAdvice({...b,economy:{...b.economy,level:9,hp:20}},route,null,null,
    {rolls:10},r.offer).action,/合 2 星，暂不 D/);
  strict.equal(b.economy.gold,74);
  strict.deepEqual(b.units,[id]);
  console.log('PASS • trusted pairs, independent single-card budgets, interest, reroll and level conflicts');
}
const b={traits:{护卫:4},units:['2563','2567','2561'],shop:['4559'],economy:{level:6,hp:38,gold:39},items:['1003','1004']};
const rank=board=>E.rank(db,board,{codesOnly:true});
const first=rank(b)[0];
strict.equal(first.c.name,'6护卫');
strict.equal(first.gears.filter(g=>g.type==='craft').length,1);
strict.equal(first.gears.find(g=>g.type==='craft').equipId,'2017');
strict.equal(E.transition(db,b,first).ids.length,6);
const rival={id:first.c.compId,units:[]};
const after=rank({...b,rivals:[rival,null]}).find(r=>r.c===first.c);
strict.equal(after.contested.length,1);strict.ok(after.score<first.score);
const goal=rank(b).at(-1).c;
strict.equal(rank({...b,lock:goal.compId})[0].c,goal);
const depends=rank(b).find(r=>r.c.conditions.length);
if(depends){
  const id=String(depends.c.conditions[0].value);
  const adjusted=rank({...b,augments:[id]}).find(r=>r.c===depends.c);
  strict.ok(adjusted.score>depends.score);
  strict.equal(E.choose(db,b,depends,['3093',id,'2021'])[0].id,id);
}
const sample=E.choose(db,b,first,['2021','3093','20834']);
strict.equal(sample.length,3);strict.ok(sample.some(a=>a.why.includes('低血量')));
strict.deepEqual(E.choose(db,b,first,['','','']),[]);
const huge=E.rank(db,{...b,items:['1003','1003','1004','1004']});
strict.equal(huge.find(r=>r.c===first.c).gears.filter(g=>g.type==='craft'&&g.equipId==='2017').length,2);
const state=E.stabilize(null,{...b,match:true},10000);
strict.equal(E.stabilize(state,null,10100).held,true);
strict.equal(E.stabilize(state,null,17500),null);
console.log('PASS • lock, alternative ranking, augments, opponents, stage match, crafting without reusing items');

// Synthetic field, bench, shop and task progress. No game session or API needed.
const Season=require('../ui/season.js');
const rules={
  set:19,traits:[{name:'五杀乐队'},{name:'迅击鼓手'}],
  heroes:[
    {id:'a',name:'甲',traits:['五杀乐队','迅击鼓手']},
    {id:'b',name:'乙',traits:['五杀乐队']},
    {id:'c',name:'丙',traits:['迅击鼓手']},
    {id:'k',name:'凯尔',price:4,unlock:'7级起;4个不同的【五杀乐队】或【迅击鼓手】弈子。'},
    {id:'m',name:'莫德凯撒',unlock:'9独特星级总数的【五杀乐队】。'},
    {id:'p',name:'派克',unlock:'7级起;战斗结束时拥有85或更多金币。'},
    {id:'5550',name:'阿卡丽·K/DA',unlock:'条件甲'},
    {id:'5551',name:'阿卡丽·真实伤害',unlock:'条件乙'},
    {id:'2567',name:'萨勒芬妮',unlock:'在第2阶段选秀前刷新4次。'}
  ],
  augments:[{id:'q',name:'棱彩巡演',descText:'获得棱彩任务。  满足目标'}]
};
const phase={units:['a','b'],pieces:[['a',null,1,1,1,96],['a',null,2,2,1,98],['b',0,3,3,1,97]],economy:{level:6,gold:70},
  shop:['c'],choices:['q'],round:'3-1',confirmed:['5550']};
const current=Season.inspect(rules,phase);
strict.equal(current.tasks.k.value,1);
strict.equal(current.tasks.k.low,true);
strict.equal(current.tasks.m.value,2);
strict.ok(current.tasks.k.next.includes('备战席'));
strict.equal(current.tasks.p.value,70);
strict.equal(current.tasks['2567'].deadline,true);
strict.equal(current.tasks['5551'].blocked,true);
{
  const F=require('../ui/formation'),pair=['5550','5551'];
  const cards=Object.fromEntries(rules.heroes.map(h=>[h.id,h]));
  const fixed={row:2,col:6,stars:2,items:['123']};
  const formation=F.build(2,[pair[0]],cards,pair[0],()=>fixed);
  F.changeForm(formation,cards[pair[1]],rules);
  strict.equal(formation.carry,pair[1]);
  strict.deepEqual(formation.slots,[{...fixed,id:pair[1],name:cards[pair[1]].name}]);
  F.changeForm(formation,cards[pair[0]],{...rules,set:21});
  strict.equal(formation.carry,pair[1]);
  const board={...phase,shop:['5551']};
  const {tasks}=Season.inspect(rules,board);
  for(const id of pair){
    strict.ok(tasks[id].blocked&&tasks[id].conflict&&!tasks[id].ready);
    strict.equal(tasks[id].label,'形态待核对');
    strict.match(tasks[id].note,/冲突/);
  }
  strict.deepEqual(E.recruits(rules,{...board,tasks},{c:{heroes:pair.map(heroId=>({heroId}))}}),[]);
  const t=Season.tracker(), frame={match:true,round:'3-1',shop:pair,verifiedShop:pair};
  t.observe(rules,frame,'live');
  t.observe(rules,frame,'live');
  t.observe(rules,{...frame,shop:[],missions:pair.map(id=>({id,done:true}))},'live');
  strict.deepEqual(t.get(),{});
  const clean={match:true,round:'3-2',shop:['5551',''],missions:[{id:'k',done:true}]};
  t.observe(rules,clean,'live');
  strict.ok(t.get().k.done&&!t.get()['5551']);
  t.observe(rules,clean,'live');
  strict.ok(t.get()['5551'].done);
  t.dismiss('5551');
  t.observe(rules,{...clean,shop:['5550'],verifiedShop:['5550']},'live');
  strict.ok(!t.get()['5551']&&t.get()['5550'].done);
}
strict.equal(current.tours.length,0);
const verified=Season.inspect(rules,{...phase,economy:{level:7,gold:85},shop:['k'],augments:['q'],confirmed:[]});
strict.equal(verified.tasks.k.label,'商店可拿');
const poor=Season.inspect(rules,{...phase,economy:{level:7,gold:0},shop:['k']});
strict.equal(poor.tasks.k.label,'商店有牌');
strict.equal(poor.tasks.k.ready,true);
strict.equal(verified.tasks['5551'].blocked,false);
strict.equal(verified.tasks.p.ready,false);
strict.equal(verified.tours[0].goal,'满足目标');
strict.deepEqual(Season.inspect({...rules,set:20},phase),{tasks:{},tours:[]});
strict.equal(Season.inspect(rules,{units:['a'],pieces:[]}).tasks.k.value,null);
const candidate={heroes:[{heroId:'m'},{heroId:'k',isCarry:true}]};
strict.equal(Season.priority(candidate,current).id,'k');
strict.equal(Season.priority(candidate,verified).id,'m');
console.log('PASS • unlock progress, distinct deploys, star counts, mutually exclusive forms, shop, quests and season scope');

const catalog={...rules,heroes:[...rules.heroes,
  {id:'4557',name:'金克丝',unlock:'7级起;3件装备配备在1个【离子火花】弈子身上。'},
  {id:'7553',name:'娑娜',price:5,unlock:'10级起;【合奏】弈子在玩家对战期间【灵光一闪】15次。'}]};
const log=Season.tracker();
const observe=(missions,now=1000,other={},mode='live')=>{
  log.observe(catalog,{match:true,round:'3-1',missions,...other},mode,now);
  return Season.inspect(catalog,{...phase,economy:{level:10},readings:log.get()}).tasks;
};
const sona=n=>({id:'7553',current:n,total:15});
const count=n=>({id:'k',current:n,total:4});
let parsed=observe([count(3),sona(12),{id:'4557',current:2,total:3}]);
strict.equal(parsed.k.value,3);
strict.equal(parsed['4557'].value,2);
strict.match(parsed['7553'].next,/再触发 3 次/);
strict.equal(observe([count(4)]).k.ready,false);
strict.equal(observe([count(4)]).k.label,'等结算');
strict.equal(observe([count(1)]).k.value,1);
strict.equal(observe([sona(9)],1100)['7553'].value,12);
strict.ok(observe([],1250)['7553'].reading.stale);
strict.ok(!observe([],9000).k.reading);
strict.equal(observe([],9200)['7553'].value,12);
strict.equal(observe([{...sona(13),done:true}])['7553'].ready,false);
strict.equal(observe([{id:'7553',done:true}],9500)['7553'].ready,true);
strict.ok(observe([],31000)['7553'].reading.fresh);
strict.ok(!observe([],33000,{round:'3-2'})['7553'].reading.fresh);
log.dismiss('7553');
strict.equal(observe([{id:'7553',done:true}])['7553'].ready,false);
log.clear();
strict.ok(!observe([count(3)],1000,{match:false}).k.reading);
strict.ok(!observe([count(3)],1000,{choices:['q']}).k.reading);
strict.ok(!observe([{id:'k',current:1,total:3}]).k.reading);
strict.ok(!observe([],1000,{shop:['k']}).k.reading);
strict.equal(observe([],2000,{shop:['k']}).k.reading.source,'seen');
strict.ok(observe([],3000).k.ready);
strict.ok(!observe([],4000,{},'clipboard').k.ready);
strict.ok(observe([count(3)],5000,{},'once').k.fromPanel);
log.clear();
strict.deepEqual(log.get(),{});
const only=observe([sona(11)]);
strict.equal(Season.focus(candidate,{tasks:only}).id,'7553');
strict.equal(Season.focus(candidate,{tasks:only,lock:'a'}).id,'k');
log.clear();
const dual={heroes:[{heroId:'k',isCarry:true},{heroId:'7553'}]};
const initial=observe([count(2),sona(4)]);
strict.equal(Season.priority(dual,{tasks:initial}).id,'k');
const updated=observe([count(2),sona(5)]);
strict.equal(Season.priority(dual,{tasks:updated}).id,'7553');
strict.equal(Season.priority(dual,{tasks:observe([count(2),sona(5)])}).id,'7553');
strict.equal(Season.priority(dual,{tasks:observe([count(3),sona(5)])}).id,'k');
console.log('PASS • visible missions, actionable counts, shop evidence, corrections, expiry and isolation');

{
  const b={round:'4-3',units:[units[0],'3212'],shop:[],economy:{gold:59,hp:48,level:7,xp:[21,48]},
    rivals:[{id:'1',units:[]},{id:'1',units:[units[0]],inferred:true,observed:'4-2'}],augments:['8888'],lock:'1'};
  const r=E.rank(db,b);
  strict.equal(r[0].pressure,1.65);
  const plan=E.route(b,r[0],r);
  strict.deepEqual([plan.cost,plan.floor,plan.rolls,plan.pivot],[28,50,3,'']);
  strict.equal(E.route({...b,lock:''},r[0],r).pivot,'2');
  strict.equal(E.competition(team,b.rivals,'5-3').length,1);
  strict.equal(E.route({...b,economy:{gold:4,hp:21}},r[0],r).floor,0);
  strict.equal(E.route({...b,economy:{}},r[0],r).rolls,null);
  console.log('PASS • rolling plan, lock, shared carries, expiry and reserve');
}

{
  const heroes=['1','2','3'].map(id=>({id,traits:['甲','乙']}));
  const b={traits:{甲:1,乙:2},units:['1'],pieces:[['1',0]],tasks:{'3':{blocked:true}}};
  strict.deepEqual(E.possible(heroes,b).map(h=>h.id),['2']);
  b.pieces[0][1]=null;
  strict.deepEqual(E.possible(heroes,b),[]);
  strict.deepEqual(b.units,['1']);
}

{
  const b={lock:'1',units:[units[0],units[1],'3212'],shop:[units[0],units[1],'temp'],pieces:[[units[0],0,1,120,710,96],[units[1],1,2,180,710,93]],
    economy:{level:6,hp:60,gold:22},tasks:{[units[2]]:{blocked:true}},augments:['8888'],rivals:[{id:'1',units:[]},{id:'1',units:[]}]};
  const rows=E.rank(db,b),r=rows[0];
  const review={need:['temp',units[2]],ids:['temp']};
  const targets=E.recruits({...db,heroes:[{id:'temp',name:'过渡牌',price:1}]},b,r,review);
  strict.equal(targets[0].role,'升星');
  strict.equal(targets.find(h=>h.heroId==='temp').role,'过渡');
  strict.ok(!targets.some(h=>[units[1],units[2]].includes(h.heroId)));
  strict.equal(E.reconsider(b,r,rows)?.id,'2');
  strict.equal(b.lock,'1');
  for(const extra of [{choices:['2021']},{combat:true},{rolling:true},{lock:''},{pieces:[[units[0],1,2]]}]){
    strict.equal(E.reconsider({...b,...extra},r,rows),null);
  }
  strict.equal(E.reconsider(b,r,[r,{...rows[1],required:['missing']}]),null);
  strict.equal(E.reconsider(b,r,[r,{...rows[1],pressure:1}]),null);
  strict.equal(E.reconsider({...b,tasks:{3211:{blocked:true}}},r,rows),null);
  const urgent={...b,units:['3211','3212'],economy:{hp:19,level:8},rivals:[]};
  const options=E.rank(db,urgent);
  strict.equal(E.reconsider(urgent,options[0],options)?.id,'2');
  strict.equal(E.reconsider({...urgent,economy:{hp:90,level:8}},options[0],options),null);
  strict.equal(E.choose(db,b,rows[1],['2021','3093','8888'])[0].i,2);
  console.log('PASS • locked recruits, transition units, upgrade evidence, optional pivots and augment positions');
}

{
  const first=fixture('old','原阵',['a','b','c','d'],'护卫');
  const alt=fixture('new','备选',['z','b','c','e','f'],'游侠');
  const names={a:'晨星',b:'前排甲',c:'前排乙',d:'旧阵辅助',z:'夜羽',e:'副核',f:'替补'};
  for(const h of [...first.heroes,...alt.heroes])h.heroName=names[h.heroId];
  first.heroes[2].isCore=true;
  alt.heroes[3].isSubCarry=true;
  alt.conditions=[{type:'hex',value:'key'}];
  alt.equips=[{heroId:'z',equipId:'sword'},{heroId:'z',equipId:'part'}];
  const data={...db,hex:{...db.hex,key:'夜羽专属'},comps:[first,alt],items:[
    {id:'sword',name:'成品剑',type:'成型装备',synthesis1:'part',synthesis2:'part'},
    {id:'part',name:'剑柄',type:'基础装备'}]};
  const b={round:'4-2',lock:'old',economy:{hp:52,gold:54,level:8},units:['a','b','c','e'],shop:['z'],
    pieces:[['a',null,1,100,200,96]],items:[],tasks:{},augments:['key'],
    rivals:[0,1].map(n=>({id:'old',method:'手动记录',units:[],private:'NEVER_SHOW'+n}))};
  const ranked=E.rank(data,b);
  const offer=(changes={},catalog=data,rows=ranked)=>E.reconsider({...b,...changes},rows[0],rows,catalog);
  const incomplete={...data,hex:{}};
  strict.equal(offer({},incomplete,E.rank(incomplete,b)),null);
  strict.equal(E.missingConditions(data,alt,{augments:[],choices:['key']}).length,1);
  strict.equal(E.missingConditions(data,alt,b).length,0);
  const turn=offer();
  strict.deepEqual(Object.keys(turn).sort(),['detail','id','name','reason','signature']);
  strict.equal(turn.id,'new');
  strict.ok(turn.reason.length<=25);
  strict.match(turn.reason,/手动记录/);
  strict.match(turn.detail,/可留前排甲、前排乙、副核.*还缺主力夜羽。晨星不在新阵名单。新主力到手前，先别拆现有阵容/);
  strict.doesNotMatch(JSON.stringify(turn),/NEVER_SHOW|已买|已上场|卖掉|换下|掉羁绊|4-2/);
  strict.equal(b.lock,'old');
  strict.equal(offer({round:'4-3',economy:{...b.economy,gold:42},units:['e','c','a','b']}).signature,turn.signature);
  const held=offer({units:['a','b','c','z']});
  strict.notEqual(held.signature,turn.signature);
  strict.match(held.detail,/主力夜羽已在手，还缺核心副核。.*过渡/);
  strict.equal((held.reason+held.detail).split('夜羽').length,2);
  strict.doesNotMatch(held.reason,/晨星还没到/);
  const star=offer({units:['a','b','c','z'],pieces:[['z',1,2,1,2,91]]});
  strict.notEqual(star.signature,held.signature);
  strict.equal(offer({units:['a','b','c','z'],pieces:[['z',2,2,3,4,91]]}).signature,star.signature);
  for(const changes of [{units:['b','c']},{units:['a','b','c','d','e']},{units:[]},
    {rivals:b.rivals.slice(0,1)},{draft:true},{augments:[]},{choices:['key']},
    {tasks:{z:{ready:false}}},{tasks:{f:{ready:false}}},{tasks:{z:{ready:true,blocked:true}}},
    {tasks:{a:{blocked:true}},pieces:[['a',null,2,100,200,99]]}]){
    strict.equal(offer(changes),null);
  }
  strict.equal(offer({}, {...data,heroes:[{id:'z',unlock:'未核实'}]}),null);
  // Match a physical finished item to a playable member. Neither a recipe,
  // a component nor a stale offer from a previous ranking establishes this.
  const gearOnly={units:[],shop:[],items:['sword']};
  const gear=offer(gearOnly);
  strict.match(gear.detail,/已有成装成品剑，还缺主力夜羽/);
  strict.doesNotMatch(gear.detail,/交给|已在手|换装/);
  strict.equal(offer({...gearOnly,items:['part','sword','part']}).signature,gear.signature);
  strict.equal(offer({...gearOnly,items:['part','part']}),null);
  strict.equal(offer(gearOnly,{...data,items:[]}),null);
  strict.equal(offer(gearOnly,data,[ranked[0],{...ranked[1],c:{...alt,equips:[{heroId:'other',equipId:'sword'}]}}]),null);
  const seen={id:'old',units:['a','c'],copies:{a:1},inferred:true,observed:'4-2'};
  strict.match(offer({rivals:[seen,{...seen}]}).reason,/近期侦察/);
  for(const incomplete of [{observed:'5-1'},{observed:'3-2'},{observed:''},{copies:{}},{units:['c']}]){
    strict.equal(offer({rivals:[seen,{...seen,...incomplete}]}),null);
  }
  strict.equal(offer({rivals:[...b.rivals,{id:'new',units:[]}]}),null);
  const gate={units:['e'],rivals:[],tasks:{a:{deadline:true,ready:false}}};
  strict.match(offer(gate).reason,/期限/);
  strict.equal(offer({...gate,tasks:{a:{deadline:true,ready:true}}}),null);
  strict.equal(offer({...gate,units:[],shop:['e','z']}),null);
  console.log('PASS • 转阵按实物和原阵成本比较，拒绝无解锁依据、散件、旧店与过期侦察');
}

{
  const P=require('../ui/playbook');
  const b={round:'3-6',economy:{level:6,gold:74,hp:77,xp:[0,48]},units:['front'],shop:['temp'],traits:{},pieces:[],
    choices:[],items:[],augments:[],confirmed:[],rivals:[],lock:'heart'};
  const comp=fixture('heart','心之钢',['carry','locked','helper','front'],'心之钢');
  comp.heroes[0].price=5;
  const build=(ids,n)=>({heroes:ids.map(heroBaseId=>({heroBaseId})),sampleCount:n});
  const ids=['front','helper','temp','a','b','c'];
  comp.steps[0].builds=[build(['carry','locked','temp','a','b','c'],200),build(ids,12)];
  const cards=[{id:'carry',name:'厄斐琉斯',price:5,unlock:'2星【拉露恩】或【永恩】。'},
    {id:'locked',name:'拉露恩',price:4,unlock:'7级起;在战斗中登场4个不同的【心之钢】弈子。'},
    {id:'helper',name:'永恩',price:4},...['front','temp','a','b','c'].map(id=>({id,name:'棋子'+id,price:2}))];
  const data={set:19,heroes:cards,comps:[comp],hex:{},traits:[{name:'心之钢'}],items:[]};
  Object.assign(b,Season.inspect(data,b));
  const r=E.rank(data,b)[0],stage=E.transition(data,b,r),route=E.route(b,r,[r]);
  const recruits=E.recruits(data,b,r,stage);
  const plan=P.transitionPlan(data,b,r,stage,null,recruits,route);
  strict.deepEqual(plan.ids,ids);
  strict.equal(plan.source,'12 局样本');
  strict.equal(plan.find[0],'helper');
  strict.ok(!plan.find.includes('locked')&&!plan.find.includes('carry'));
  strict.ok(plan.missing.includes('temp')&&!b.units.includes('temp'));
  strict.match(plan.swap,/确认解锁.*厄斐琉斯/);
  const advice=e=>P.operatingAdvice({...b,economy:{...b.economy,...e}},route,b.tasks.carry);
  strict.match(advice({}).action,/存钱升 7 级.*先不 D/);
  strict.match(advice({}).budget,/48 金.*留 50 金还差 24 金/);
  strict.match(advice({gold:98}).budget,/升完剩 50 金/);
  strict.match(advice({hp:21}).action,/核对棋盘.*暂不 D/);
  strict.match(advice({gold:null}).budget,/金币未读清/);
  strict.match(advice({level:9}).budget,/解锁前不单独搜/);
  const waiting=P.operatingAdvice(b,{...route,cost:null},b.tasks.carry);
  strict.match(waiting.budget,/留 50 金.*经验未读清/);
  const fallback=P.transitionPlan(data,b,r,null,null,recruits,route);
  strict.equal(fallback.source,'本地推算');
  strict.ok(!fallback.ids.includes('carry')&&!fallback.ids.includes('locked'));
  const invalid={...r,c:{...comp,steps:[{peopleNum:6,builds:[build(['temp','temp'],1),build(['missing'],1),
    {heroes:[{heroBaseId:'front',heroType:1}]}]}]}};
  strict.equal(E.transition(data,b,invalid),null);
  const c={...b,...b.economy,candidates:[{id:'heart'}],items:['a','b'],choices:['','a','b'],transition:ids};
  const key=(fields,tasks=[b.tasks.carry])=>P.reviewKey({...c,...fields},tasks,comp.heroes.map(h=>h.heroId));
  strict.equal(key({}),key({shop:['other'],gold:59,xp:[4,48],items:['b'],units:['front','other']}));
  const coinTask=value=>key({gold:value},[{id:'coin',value,goldTarget:85}]);
  strict.equal(coinTask(74),coinTask(80));
  strict.notEqual(coinTask(84),coinTask(85));
  for(const changes of [{round:'4-1'},{level:7},{choices:['b','','a']},{hp:35},{units:['front','temp']},
    {pieces:[['front',true,2]]},{augments:['picked']},{lineup:['a','b']},{lock:'alt'}])strict.notEqual(key({}),key(changes));
  strict.notEqual(key({hp:35}),key({hp:36}));
  strict.notEqual(key({}),key({},[{...b.tasks.carry,value:1}]));
  const reviewTurn=(change={},tasks=[])=>{
    const context={...c,hp:78,confirmed:[],...change};
    return {context,signal:P.reviewSignal(context,tasks,comp.heroes.map(h=>h.heroId))};
  };
  const before=reviewTurn(),hold=P.reviewSchedule(before,{action:'hold',after:15},1000);
  const delay=(change,timer=25,card=false)=>P.reviewDelay(hold,reviewTurn(change),card,timer,3000);
  strict.equal(delay({adapt:{contested:true}}),13000);
  strict.equal(delay({},5),2000);
  strict.equal(delay({},25,true),0);
  strict.equal(P.reviewDelay(hold,before,false,40,18000),0);
  strict.equal(P.reviewDelay(hold,reviewTurn({},[{id:'task',ready:true}]),false,25,3000),0);
  for(const change of [{round:'5-1'},{hp:28},{hp:62},{choices:['b','a','']},{level:8},
    {deployment:['hero','front']},{pieces:[['front',false,2]]},{lock:'new'}])strict.equal(delay(change),0);
  strict.equal(P.reviewSchedule(before,{action:'hold',after:0},500).until,500);
  strict.ok(P.reviewSchedule(before,{action:'buy'},0).until<P.reviewSchedule(before,{action:'hold'},0).until);
  strict.ok(P.reviewSchedule(reviewTurn({hp:18}),{action:'hold',after:30},0).until<=1000);
  strict.ok(P.reviewSchedule(before,{action:'hold',after:999},0).until<30000);
  console.log('PASS • adaptive reviews, urgent interrupts, stage, task helpers, level gap, fallback and ordered augments');
}

{
  const P=require('../ui/playbook');
  const heroList=['a','b','c','d','e','f','g','h','i','j','k','l'].map((id,n)=>({id,name:'棋子'+id,price:2,traits:['a','b'].includes(id)?['护卫']:[]}));
  const comp=fixture('99','护卫',['a','b'],'护卫');
  comp.heroes[0].heroStarNum=3;comp.heroes[0].position='4,7';comp.heroes[1].position='1,4';
  comp.equips=[{heroId:'a',equipId:'armor'},{heroId:'b',equipId:'armor'}];
  const fixtureDb={set:19,version:'19.2d',heroes:heroList,comps:[comp],traits:[{name:'护卫',numList:'2|4'}],
    items:[{id:'armor',name:'护甲',synthesis1:'vest',synthesis2:'vest'},{id:'vest',name:'锁甲'}],hex:{}};
  const board={round:'4-2',economy:{gold:58,level:2,hp:23},lock:'99',units:heroList.map(h=>h.id),shop:[],confirmed:[],tasks:{},choices:[],traits:{护卫:1},
    rivals:[],augments:[],items:['vest','vest','vest'],pieces:[['a',null,2,670,400,98],['c',null,1,0,0,98],
      ...['b','d','e','f','g','h','i','j','k'].map((id,slot)=>[id,slot,1,0,0,98])]};
  const row=E.rank(fixtureDb,board)[0];
  const move=P.swaps(fixtureDb,board,row,null,['d'],['f']);
  strict.deepEqual([move.best.id,move.best.off,move.best.reason,move.sale.id],['b','c','开 2护卫','e']);
  strict.equal(P.swaps(fixtureDb,{...board,pieces:board.pieces.slice(0,-1)},row,null,[],[]).sale,null);
  const unknown={...board,pieces:[['',null,1,0,0,0],...board.pieces.slice(1)]};
  strict.equal(P.swaps(fixtureDb,unknown,row,null,[],[]).best,undefined);
  strict.equal(P.swaps(fixtureDb,unknown,row,null,[],[]).sale,null);
  const gear=P.equipment(fixtureDb,board,row);
  strict.deepEqual([gear.assigned.length,gear.assigned[0].heroId,gear.draft[0].now],[1,'a',true]);
  const b={...board,economy:{gold:58,level:6,hp:23},rivals:[{side:1,observed:'4-1',units:['a'],copies:{a:3}}]};
  const route=E.route(b,row,[row]);
  const plan=P.chase(fixtureDb,b,row,route,[{round:'4-1',hp:37}]);
  const tracked=plan.tracks.find(t=>t.id==='a');
  strict.deepEqual([tracked.need,tracked.rolls,tracked.calc.others,plan.danger],[6,23,3,2]);
  strict.equal(plan.tracks[0].id,'b','低血且主力已两星时，先补前排');
  strict.equal(P.odds({...fixtureDb,version:'19.3'},b,'a',3,6,2),null);
  strict.equal(P.odds(fixtureDb,{...b,tasks:{a:{ready:false}}},'a',3,6,2),null);
  strict.equal(P.odds(fixtureDb,b,'a',3,6,0).hit,0);
  strict.equal(P.finishChance(100,2,5,5,5,12),100);
  strict.equal(P.finishChance(100,2,5,5,5,11),0);
  strict.equal(P.finishChance(100,2,4,10,5,100),0);
  strict.equal(P.finishChance(10,2,10,100,1,201),null);
  const estimate=P.finishChance(50,2,10,100,1,4);
  strict.ok(estimate>19&&estimate<26);
  strict.equal(P.finishChance(50,2,10,100,1,4),estimate);
  strict.equal(P.positioning(fixtureDb,b,row,null,move.best).positions[0].col,1);
  strict.equal(P.reroll([{score:20},{score:12},{score:4,i:1}]),1);
  strict.equal(P.reroll([{score:100},{score:12},{score:4,i:1}]),null);
  const enemy=P.scout(fixtureDb,{units:['a','b'],pieces:[{name:'a',x:640,y:440,confidence:98,star:2}]},'4-2');
  strict.equal(enemy.copies.a,3);strict.equal(enemy.side,1);
  const observed={name:'a',x:640,y:440,confidence:98,star:2};
  const uncertain=P.scout(fixtureDb,{units:['a','b'],pieces:[observed,{...observed},{...observed,slot:2},
    {...observed,slot:3,confidence:62}]},'4-2');
  strict.deepEqual([uncertain.copies.a,uncertain.known,uncertain.side],[3,0,0]);
  strict.equal(P.scout(fixtureDb,{units:[],shop:['a','b']},'4-2'),null);
  const decide=(state,active=row,review=null,prior=null,history=[])=>P.plan(fixtureDb,state,active,[active],review,E.route(state,active,[active],history),[],history,new Set(),null,E.recruits(fixtureDb,state,active,review),prior);
  const hud=(state,play=decide(state),title='')=>P.hudPlan(fixtureDb,{b:state,r:row,play},title);
  const checked=decide({...board,items:['armor','armor']});
  strict.deepEqual([checked.transfer.remove,checked.transfer.add,checked.transfer.slot,checked.change],['c','b',0,'下棋子c，上棋子b']);
  strict.deepEqual(checked.gear.assigned.map(u=>[u.receiver,u.mode]),[['a','直接给'],['b','上场后']]);
  strict.equal(P.overlayFocus({play:checked,b:board,r:row,recruits:[]},checked.change).portrait,'b');
  for(const pieces of [[...board.pieces,['l',0,1,0,0,95]],[...board.pieces,['b',8,1,0,0,95]],
    board.pieces.map(p=>p[0]==='c'?['c',null,2,0,0,98]:p),unknown.pieces]){
    strict.equal(decide({...board,pieces}).transfer,null);
  }
  strict.equal(P.swaps(fixtureDb,board,row,null,new Set(['c']),[]).best,undefined);
  strict.equal(decide({...board,rolling:true}).gear.assigned.length,0);
  strict.equal(decide({...board,combat:true}).transfer,null);
  const reserve={...board,units:['c','b'],pieces:board.pieces.slice(1,3),items:['armor']};
  const fit={build:[{heroBaseId:'c',position:'4,2'}],ids:['c']};
  strict.equal(P.equipment(fixtureDb,reserve,row,fit).assigned[0].temp,'c');
  const held=P.equipment(fixtureDb,reserve,row,fit,{add:'b',remove:'c'}).assigned[0];
  strict.deepEqual([held.temp,held.receiver,held.mode],[undefined,undefined,'先留']);
  const later={...board,items:[],pieces:board.pieces.map(p=>p[0]==='c'?['c',null,2,0,0,98]:p),
    economy:{level:2,gold:74,hp:70,xp:[0,24]}};
  const fill=decide(later);
  strict.deepEqual([fill.tempo.fill.id,fill.tempo.fill.level,fill.timing.level,fill.tempo.upgrade.threshold],['b',3,true,74]);
  const winning=decide({...later,streak:3});
  strict.equal(winning.strategies[0],'win_streak');
  strict.ok(decide({...later,streak:-3}).strategies.includes('loss_streak'));
  for(const streak of [null,0,1,-1,31,'3']){
    strict.ok(!decide({...later,streak}).strategies.some(k=>k.endsWith('_streak')));
  }
  const frontComp={...comp,heroes:comp.heroes.map((u,i)=>i?u:{...u,position:'2,2'})};
  const front={...row,c:frontComp};
  const scouted={...later,rivals:b.rivals};
  strict.ok(decide(scouted,front).strategies.includes('position'));
  strict.ok(!decide(later,front).strategies.includes('position'));
  strict.ok(!decide(scouted).strategies.includes('position'));
  strict.ok(!decide({...scouted,round:'5-7'},front).strategies.includes('position'));
  strict.ok(!decide({...scouted,pieces:later.pieces.filter(([id])=>id!=='a')},front).strategies.includes('position'));
  strict.equal(decide({...later,economy:{...later.economy,gold:73}}).timing.level,false);
  strict.equal(decide({...later,economy:{...later.economy,xp:[-1,24]}}).tempo.upgrade,null);
  for(const gold of [8,29,33,44,53,70,74]){
    const turn={...later,economy:{...later.economy,gold}};
    strict.equal(decide(turn).tempo.upgrade.threshold,74);
    strict.equal(decide(turn).tempo.upgrade.gap,Math.max(0,74-gold));
    strict.ok(decide(turn).strategies.includes('chase'));
  }
  strict.equal(decide({...later,economy:{...later.economy,gold:34,xp:[16,24]}}).tempo.upgrade.threshold,38);
  const pair={...board,pieces:[['a',null,1,340,350,94],['a',2,1,0,0,98]],units:['a'],items:[],
    economy:{level:5,gold:68,hp:28,xp:[12,24]}};
  const urgent=decide(pair);
  strict.deepEqual([urgent.timing.id,urgent.timing.max,urgent.timing.keep,urgent.tempo.roll.stop],['a',3,62,'合 2 星停']);
  strict.match(urgent.immediate,/D 3 次内找棋子a，62 金停/);
  strict.equal(P.overlayFocus({play:urgent,b:pair,r:row,recruits:[]},urgent.immediate).portrait,'a');
  strict.deepEqual(hud(board,checked).gear,[]);
  strict.deepEqual(hud({...board,items:['armor']},checked).gear,[{item:'armor',to:'a',mode:'give'}]);
  const flow=hud({...board,items:['armor','armor']},checked);
  strict.deepEqual(flow.change,{add:'b',off:'c',slot:1});
  strict.deepEqual(flow.gear.map(g=>[g.item,g.to,g.mode]),[['armor','a','give'],['armor','b','after']]);
  strict.equal(hud({...board,combat:true},checked),undefined);
  strict.equal(hud({...board,rolling:true},checked),undefined);
  strict.equal(hud({...board,choices:['x']},checked),undefined);
  strict.deepEqual(hud(pair,urgent).pace,{kind:'roll',id:'a',max:3,keep:62,star:2});
  strict.deepEqual(hud(pair,urgent,'最多 D 1 次找棋子a · 66 金停').pace,{kind:'roll',id:'a',max:1,keep:66,star:2});
  strict.equal(hud(pair,urgent,'最多 D 1 次找棋子b · 66 金停'),undefined);
  strict.deepEqual(hud(pair,urgent,'先留钱，不刷新').pace,{kind:'hold'});
  strict.deepEqual(urgent.strategies,['stabilize','roll','merge']);
  strict.deepEqual(decide({...pair,choices:['x']}).strategies,['augment']);
  strict.equal(decide({...pair,tasks:{a:{id:'a',ready:false}}}).strategies[0],'unlock');
  const again=(gold,round=pair.round)=>decide({...pair,round,economy:{...pair.economy,gold}},row,null,urgent.tempo.window);
  strict.deepEqual([again(66).timing.max,again(66).timing.keep],[2,62]);
  strict.equal(again(63).tempo.roll.stopped,true);
  strict.equal(again(62).strategies[0],'stop');
  strict.equal(again(62,'4-3').timing.max,3);
  strict.equal(decide(pair,row,null,again(62).tempo.window).timing.max,0);
  const odd=decide({...pair,economy:{...pair.economy,gold:69}});
  strict.equal(odd.timing.keep,63);
  const fragile={...pair,units:['b'],pieces:pair.pieces.map(p=>['b',...p.slice(1)]),economy:{...pair.economy,hp:60,level:6}};
  const hurt=decide(fragile,row,null,null,[{round:'4-1',hp:72}]);
  strict.deepEqual([hurt.strategies[0],hurt.timing.id,hurt.timing.max],['pressure','b',3]);
  strict.equal(decide(fragile,row,null,null,[{round:'3-4',hp:72}]).timing.id,'a');
  strict.deepEqual([hud(later,fill).pace.kind,hud(later,fill).pace.at,hud(later,fill).pace.fill],['level',74,'b']);
  const handoff=decide(reserve,row,fit);
  strict.equal(handoff.gear.assigned[0].receiver,'c');
  strict.equal(P.overlayFocus({play:handoff,b:reserve,r:row,recruits:[]},handoff.equip).portrait,'c');
  const steady=changes=>decide({...pair,economy:{...pair.economy,hp:77,...changes}});
  strict.deepEqual([steady({}).tempo.roll.level,steady({}).timing.max,steady({level:6}).timing.max],[6,0,5]);
  strict.equal(steady({level:6,gold:53}).tempo.roll.threshold,54);
  strict.equal(steady({level:6,gold:null}).timing.max,0);
  strict.equal(decide({...pair,shop:['a']}).timing.max,0);
  strict.equal(decide({...pair,tasks:{a:{ready:false}}}).timing.max,0);
  const finish={...pair,pieces:[['a',null,3,200,300,98]]};
  strict.equal(E.route(finish,row,[row]).target,8);
  const carry={...row,c:{...comp,heroes:[comp.heroes[0],{...comp.heroes[1],price:1,heroStarNum:3}]}};
  strict.equal(E.route(pair,carry,[carry]).target,6);
  strict.equal(E.route(pair,{...carry,pressure:2},[carry]).target,8);
  const nine=fixture('9','九人口',heroList.slice(0,9).map(h=>h.id),'护卫');
  nine.heroes[1].isCore=true;
  // Keep the late board for planning without turning it into a prompt at 2-3.
  const opening={...row,c:{...nine,heroes:nine.heroes.map((h,i)=>i===0?{...h,price:5}:h)},offer:null};
  const early={...board,round:'2-3',units:[],pieces:[],shop:[],items:[],economy:{level:5,gold:0,hp:100,xp:[2,20]}};
  const openingTurn=(e={},r=opening)=>{
    const b={...early,economy:{...early.economy,...e}},play=decide(b,r);
    const plan=title=>P.hudPlan(fixtureDb,{b,r,play},title)?.pace;
    return {play,plan};
  };
  const {play:opener,plan:openingHud}=openingTurn();
  strict.equal(opener.adapt.target,9);
  strict.equal(opener.tempo.upgrade.threshold,70);
  strict.deepEqual([opener.timing.level,opener.timing.max,opener.timing.saving],[false,0,10]);
  strict.match(opener.immediate,/存到 10 金.*先不 D/);
  strict.doesNotMatch([opener.memory,opener.tempo.next,opener.adjustment].join(' '),/9 级|70 金/);
  strict.ok(!opener.transition.find.includes('a')&&opener.transition.find.length);
  strict.deepEqual(openingHud(),{kind:'plan',round:'2-5',level:6,mode:'wait',fill:''});
  strict.deepEqual(openingHud('先留钱，不刷新'),openingHud());
  strict.equal(openingHud('升到 6 级 · 约 20 金')?.kind,undefined);
  for(const gold of [1,9,10,19,21,37,49]){
    const {play,plan}=openingTurn({gold});
    strict.equal(play.timing.saving,10*(1+Math.floor(gold/10)));
    strict.equal(plan().round,'2-5');
    strict.equal(play.tempo.roll,undefined);
  }
  for(const gold of [50,69,70]){
    const {play,plan}=openingTurn({gold});
    if(gold>=70)strict.deepEqual([plan().kind,plan().now,plan().when,plan().seek],['level',true,0,'']);
    else strict.deepEqual([plan().kind,plan().mode],['plan','check']);
    strict.equal(play.timing.level,gold>=70);
    strict.doesNotMatch(play.tempo.next,/9 级/);
  }
  strict.equal(openingTurn({gold:8,xp:[14,20]}).plan().now,true);
  strict.equal(openingTurn({gold:9,hp:23}).plan(),undefined);
  strict.equal(openingTurn({gold:null}).plan(),undefined);
  strict.equal(openingTurn({xp:null}).plan().mode,'check');
  const offer=E.shopOffer([{heroId:'b',heroName:'棋子b',merge:2,price:2}],7);
  const come=openingTurn({gold:7},{...opening,offer});
  strict.equal(come.plan(),undefined);
  strict.equal(come.play.tempo.purchase.left,5);
  strict.equal(come.play.timing.saving,undefined);
  console.log('PASS • early interest steps, next level only, current draws, priority buys and low health');
  const late={...board,economy:{level:8,gold:74,hp:70,xp:[24,48]},
    pieces:nine.heroes.map((h,n)=>[h.heroId,n===8?0:null,n<2?2:1,50+n*75,400,98])};
  strict.equal(E.route(late,{c:nine},[]).target,9);
  strict.ok(decide(late,{...row,c:nine}).strategies.includes('nine'));
  const four={...row,c:{...comp,heroes:[{...comp.heroes[0],price:4,heroStarNum:2},comp.heroes[1]]}};
  strict.ok(decide(later,four).strategies.includes('four'));
  late.pieces[1][2]=1;
  strict.equal(E.route(late,{c:nine},[]).target,8);
  console.log('PASS • verified swaps, item handoff, next slot, low-health pair and bounded roll windows');
  console.log('PASS • bench safeguards, trait changes, item order, roll estimates, placement, rerolls and scouts');
}

{
  // S19 PC split board. The temporary pieces must never become a new lock.
  const db=require('./smeech.json');
  const core=['5564','4569','3566','3558','2556','4554','1551','5565','5567'];
  const left=['1550','2550','2555','3552','4561','1562','2558','3554'];
  const team={imported:true,compId:'imported',heroes:core.map(heroId=>({heroId}))};
  const make=(changes={})=>{
    const b={lock:'imported',round:'5-1',economy:{level:9,gold:25,hp:61},
      pieces:left.map((id,i)=>[id,null,1,100+i*50,400,96]),units:left,shop:[],traits:{},readings:{},...changes};
    Object.assign(b,Season.inspect(db,b));
    return b;
  };
  const inspect=changes=>Season.smeech(db,make(changes),team);
  strict.equal(Season.smeech(db,make({lock:''}),team),undefined);
  strict.equal(Season.smeech(db,make(),{...team,heroes:team.heroes.slice(0,8)}),undefined);
  strict.equal(Season.smeech({...db,set:16},make(),team),undefined);
  strict.equal(Season.forComp(team,make())[0].id,'7552');
  strict.equal(Season.activeTraits(db,[...left,...left,'5564']).length,8);
  strict.equal(Season.activeTraits(db,[...left,'3558']).length,9);
  strict.equal(Season.activeTraits(db,[...left,'2553']).length,10);
  const onField=make().pieces,units=[...left,'3558'];
  const bench=inspect({units,pieces:[...onField,['3558',0,2,0,0,99]]});
  strict.equal(bench.value,8);
  strict.match(bench.step,/上奎桑提/);
  strict.match(bench.detail,/开心之钢/);
  const {overlayFocus}=require('../ui/playbook');
  const hand={b:make(),play:{},quest:bench,r:{},recruits:[]};
  strict.equal(overlayFocus(hand,bench.step).portrait,'3558');
  strict.deepEqual(overlayFocus(hand,'先留钱，不刷新'),{});
  strict.deepEqual(overlayFocus({...hand,b:{combat:true}},bench.step),{});
  const wanted={heroName:'崔斯特',heroId:'5564',price:5};
  const shop={...hand,b:{shop:['5564']},r:{offer:E.shopOffer([wanted],60)},recruits:[wanted]};
  strict.deepEqual(overlayFocus(shop,'拿下崔斯特 · 5 金'),{shopHero:'5564'});
  strict.deepEqual(overlayFocus(shop,shop.r.offer.focus),{shopHero:'5564'});
  strict.deepEqual(overlayFocus({...shop,b:{shop:[]}},'拿下崔斯特 · 5 金'),{});
  strict.deepEqual(overlayFocus({...shop,b:{rolling:true}},shop.r.offer.focus),{});
  strict.equal(inspect({units,pieces:[...onField,['3558',null,2,0,0,40]]}).value,8);
  strict.equal(inspect({units:[...left,'2553'],shop:['3558']}).ninth,'2553');
  strict.equal(inspect({shop:['3558']}).value,8);
  const sett=(level,units=[])=>inspect({round:'2-3',units,pieces:units.map((id,i)=>[id,null,1,i,0,98]),shop:['1559'],economy:{level,gold:29,hp:95}});
  for(const lv of [undefined,4,7,8]){
    const early=sett(lv);
    strict.ok(!early.recruit.includes('1559')&&!early.keep.includes('1559'));
    strict.doesNotMatch(early.step,/瑟提/);
  }
  strict.ok(!sett(8,left.slice(0,6)).recruit.includes('1559'));
  strict.equal(sett(8,left.slice(0,7)).ninth,'1559');
  strict.equal(sett(8,left).ninth,'1559');
  strict.match(sett(9,left).step,/留瑟提/);
  strict.match(sett(9,left).detail,/开心之钢/);
  strict.equal(sett(9,units).ninth,'3558');
  strict.ok(!sett(9,units).recruit.includes('1559'));
  strict.match(inspect({shop:['3558']}).step,/留奎桑提 · 3 金/);
  for(const gold of [null,0,2])
    strict.doesNotMatch(inspect({shop:['3558'],economy:{level:9,gold}}).step,/留\s*奎桑提|买|拿下/);
  strict.match(inspect({economy:{level:8,hp:23,gold:17}}).step,/稳血/);
  strict.match(inspect({economy:{level:8,hp:60,gold:46,xp:[28,68]}}).step,/升 9 约 40 金/);
  const full={units,pieces:[...onField,['3558',null,2,0,0,99]]};
  strict.equal(inspect(full).met,true);
  strict.equal(inspect(full).ready,false);
  const panel=(current,stale=false,done=false)=>({'7552':{source:'panel',current,total:9,stale,done}});
  strict.equal(inspect({...full,readings:panel(6)}).value,6);
  strict.ok(inspect({...full,readings:panel(6)}).panel);
  strict.ok(!inspect({...full,readings:panel(6,true)}).panel);
  strict.equal(inspect({...full,readings:panel(6,true)}).value,9);
  strict.equal(inspect({readings:panel(9)}).ready,false);
  strict.equal(inspect({readings:panel(9),economy:{level:8}}).met,false);
  strict.deepEqual(inspect({readings:panel(9)}).recruit,[]);
  strict.deepEqual(inspect({readings:panel(9,false,true)}).recruit,['7552']);
  strict.match(inspect({shop:['7552'],economy:{level:9,gold:0}}).step,/核对金币/);
  strict.match(inspect({readings:panel(9),combat:true}).step,/等结算/);
  const boardWith=(ids,bench,level=9,done=false)=>({
    economy:{level,gold:27,hp:71},units:[...ids,...bench],
    pieces:[...ids.map((id,i)=>[id,null,1,i,0,98]),...bench.map((id,i)=>[id,i,1,0,0,97])],
    readings:done?panel(9,false,true):{}
  });
  const six=['1550','2550','2555','3552','1562','1563'];
  strict.match(inspect(boardWith(six,['3554'],7)).step,/巴德/);
  const swap=inspect(boardWith([...six,'3554'],['4561','2558'],8));
  strict.match(swap.step,/下吉格斯，上梅尔/);
  strict.equal(overlayFocus({...hand,quest:swap},swap.step).portrait,'4561');
  strict.match(inspect(boardWith([...left,'1563'],['3558'])).step,/下吉格斯，上奎桑提/);
  strict.ok(!inspect({...boardWith([...left,'1563'],['3558']),readings:panel(9)}).transfer);
  const after=boardWith(units,['2556'],9,true);
  strict.match(inspect(after).step,/下俄洛伊，上贾克斯/);
  strict.ok(!inspect({...after,combat:true}).transfer);
  strict.ok(!inspect({...after,choices:['1']}).transfer);
  strict.ok(!inspect({...after,pieces:after.pieces.slice(0,-1),shop:['2556']}).transfer);
  strict.ok(!inspect({...after,pieces:after.pieces.map(p=>p[0]==='2555'?[p[0],null,3,0,0,94]:p)}).transfer);
  strict.match(inspect(boardWith(core,['7552'],10,true)).step,/上史密奇/);
  console.log('PASS • S19 temporary lineup, ninth-unit alternatives, mission evidence and spending limits');
}

{
  const P=require('../ui/playbook');
  const base=fixture('701','共用标题',['a','b','c','d'],'测试');
  const [carry,tank,side]=base.heroes;
  for(const unit of base.heroes){unit.price=4;unit.heroName='弈子'+unit.heroId;}
  Object.assign(tank,{isCore:true,position:'1,4'});
  Object.assign(side,{isCore:true,position:'4,1'});
  base.equips=[{heroId:'a',equipId:'sword'},{heroId:'b',equipId:'armor'},{heroId:'c',equipId:'orb'}];
  const alt={...base,compId:'702',heroes:[carry,tank,{...side,isCore:false},{...base.heroes[3],isCore:true}]};
  const lib={set:99,version:'test',heroes:base.heroes.map(h=>({id:h.heroId,name:h.heroName,price:4,traits:[]})),
    items:['armor','orb','sword','vest'].map(id=>({id,name:id,...(id==='armor'?{synthesis1:'vest',synthesis2:'vest'}:{})})),
    comps:[base,alt],traits:[],hex:{}};
  const empty={round:'4-2',economy:{level:8,hp:70,gold:64,xp:[0,32]},units:[],shop:[],pieces:[],rivals:[],traits:{},items:[],choices:[],tasks:{},augments:[],lock:'701'};
  const think=(changes={},history=[])=>{
    const b={...empty,...changes,economy:{...empty.economy,...changes.economy}};
    const rows=E.rank(lib,b),r=rows[0],route=E.route(b,r,rows,history),review=E.transition(lib,b,r);
    const recruits=E.recruits(lib,b,r,review,route);
    r.offer=E.shopOffer(recruits.filter(h=>b.shop.includes(h.heroId)),b.economy.gold);
    const play=P.plan(lib,b,r,rows,review,route,[],history,new Set(),null,recruits);
    return {play,route,r,review,action:P.hudPlan(lib,{b,play,r})};
  };
  strict.deepEqual([think().play.timing.id,think().play.timing.max],['a',3]);
  strict.equal(think({items:['orb']}).play.timing.id,'c');
  const craft=think({items:['vest','vest']});
  strict.deepEqual([craft.play.timing.id,craft.play.timing.max,craft.play.adapt.gear],['b',4,['armor']]);
  strict.equal(think({items:['vest']}).play.timing.id,'a');
  strict.equal(think({economy:{hp:31}}).play.timing.id,'b');
  strict.match(think({economy:{hp:31}}).play.adjustment,/31 血，先补前排/);
  strict.equal(think({economy:{gold:55}}).play.timing.max,0);
  strict.deepEqual(think({economy:{gold:56}}).action.pace,{kind:'roll',id:'a',max:1,keep:54,star:0});
  const opponent={id:'701',observed:'4-2',units:['a'],copies:{a:3}};
  strict.equal(think({rivals:[opponent]}).play.timing.id,'b');
  strict.match(think({rivals:[opponent]}).play.adjustment,/对手约有 3 张弈子a，先补弈子b/);
  strict.equal(think({rivals:[{...opponent,observed:'3-2'}]}).play.timing.id,'a');
  const shelf=think({items:['orb'],shop:['a','c']});
  strict.equal(shelf.r.offer.targets[0].heroId,'c');
  strict.equal(shelf.play.timing.max,0);
  strict.equal(shelf.play.money.tracks[0].have,0);
  strict.equal(think({items:['orb'],tasks:{c:{id:'c',ready:false,blocked:true}}}).play.timing.id,'a');
  const pair={units:['b'],pieces:[['b',null,1,230,456,98],['b',0,1,0,0,98]],economy:{level:7}};
  strict.equal(think(pair).play.timing.max,0);
  strict.equal(think(pair,[{round:'4-1',hp:85}]).play.timing.max,3);
  strict.equal(think(pair,[{round:'3-1',hp:85}]).play.timing.max,0);
  const noLead={...base,heroes:base.heroes.map(h=>({...h,isCore:false,isCarry:false}))};
  strict.equal(E.profile(noLead).lead.heroId,'a');
  strict.equal(think({lock:'702'}).r.c.compId,'702');
  strict.equal(think({lock:'701'}).route.plan.support.heroId,'c');
  strict.equal(think({lock:'702'}).route.plan.support.heroId,'d');
  const fallback=E.profile({...alt,equips:[]});
  strict.equal(fallback.support.heroId,'d');
  console.log('PASS • lineup roles, crafted items, shop alternatives, recent rivals, heavy loss and real stop balance');
}

{
  const db=require('./smeech.json'),P=require('../ui/playbook');
  const hero=id=>db.heroes.find(h=>h.id===id);
  const core=['5564','5567','5553','3559','4559','2556','3557','5559'];
  const team=E.customTeam('',core.map(id=>hero(id).name).join(' '),db).team;
  const ids=['1550','2550','2555','3552','4561','1562','2558','3554','2553'];
  const ocean=['2564','1560','1550','2550','2551','1562'];
  const field=[...ocean,'2556','3554','5553'];
  const bench=ids.filter(id=>!field.includes(id));
  const frame=(on,off=[],level=9,more={})=>{
    const b={lock:'imported',round:'4-5',economy:{hp:61,level,gold:55},shop:[],traits:{},readings:{},items:[],choices:[],
      units:on.concat(off),pieces:on.map((id,i)=>[id,null,1,i,20,99]).concat(off.map((id,i)=>[id,i,1,60,20,98])),...more};
    Object.assign(b,Season.inspect(db,b));
    return b;
  };
  const guide=(...args)=>Season.smeech(db,frame(...args),team);
  const local={...team,compId:'mine-main',archive:{carry:core[0]}};
  const auto={...frame(field,bench),lock:'',main:local.compId};
  strict.ok(Season.smeech(db,auto,local)?.remix);
  strict.ok(!Season.smeech(db,{...auto,main:'unrelated'},local));
  strict.ok(!Season.smeech(db,{...auto,lock:'other'},local));
  const read=(done=false,stale=false)=>({readings:{'7552':{source:'panel',current:9,total:9,stale,done}}});
  strict.ok(Season.split95(db,core,ids));
  strict.ok(!Season.split95(db,core.slice(0,6).concat('5561','5565'),ids));
  strict.ok(!Season.split95(db,core.slice(0,7).concat('5565'),ids));
  strict.ok(!Season.split95(db,core,ids.slice(0,8)));
  strict.ok(!Season.split95({...db,set:18},core,ids));
  strict.ok(!Season.blueprint95({...db,heroes:db.heroes.map(h=>h.id==='2551'?{...h,name:'改名'}:h)},team));
  strict.ok(!Season.smeech(db,frame(field,bench,9,{lock:''}),team));
  strict.equal(Season.activeTraits(db,ids).length,10);
  strict.equal(Season.activeTraits(db,ocean).length,5);
  const six=guide(ocean,[],6,{round:'3-2'});
  strict.ok(six.sea&&six.display.includes('2551')&&!six.recruit.includes('2553'));
  const sea5=ocean.filter(id=>id!=='2551');
  const seenShop=Season.tracker();
  const liveShop=(extra={})=>seenShop.observe(db,{match:true,round:'2-2',shop:[],...extra},'live');
  const ashOffer={shop:['1554','1550','2554','3554','2551'],verifiedShop:['2551']};
  liveShop(ashOffer);
  liveShop({shop:ashOffer.shop.slice(0,4)});
  const remembered=guide(sea5,[],6,{round:'3-2',readings:seenShop.get()});
  strict.equal(seenShop.get()['2551'].source,'seen');
  strict.doesNotMatch(remembered.step,/准备解锁|带两件装备/);
  strict.ok(!remembered.ready&&!remembered.field.includes('2551')&&!remembered.transfer);
  strict.ok(remembered.recruit.includes('2551'));
  seenShop.dismiss('2551');liveShop(ashOffer);
  strict.ok(!seenShop.get()['2551']);
  seenShop.clear();liveShop({verifiedShop:['2551']});
  strict.ok(!seenShop.get()['2551']);
  for(const key of ['scout','draft','replay','finished','lineupPage']){
    liveShop({...ashOffer,[key]:true});strict.ok(!seenShop.get()['2551']);
  }
  liveShop({shop:['2551']});
  strict.ok(!seenShop.get()['2551']);
  liveShop({events:[{kind:'buy',id:'2551'}]});
  strict.ok(seenShop.get()['2551'].done);
  seenShop.clear();strict.ok(!seenShop.get()['2551']);
  const noAsh=guide(sea5,[],6,{round:'3-2'});
  strict.match(noAsh.step,/带两件装备/);
  strict.ok(!noAsh.recruit.includes('2551'));
  const shelf=guide(sea5,[],6,{round:'3-2',shop:['2551']});
  strict.ok(shelf.recruit.includes('2551')&&!shelf.field.includes('2551')&&!shelf.transfer);
  strict.match(shelf.step,/先留艾希/);
  strict.doesNotMatch(guide(sea5,[],6,{shop:['2551'],economy:{level:6,gold:null}}).step,/先留艾希/);
  strict.equal(guide(sea5,['2551'],6).transfer.add,'2551');
  const guide8=guide(ocean,[],8);
  strict.ok(guide8.prepare&&guide8.recruit.includes('2553')&&guide8.recruit.includes('5564'));
  const roll=P.levelBudget({level:8,gold:46,hp:65},{target:9,cost:40,floor:40,levelReserve:7});
  strict.equal(roll.gap,1);
  const gearDb={...db,items:[{id:'2010',name:'鬼索'},{id:'2001',name:'无尽'}]};
  const eq=P.equipment(gearDb,frame(ocean,[],6,{items:['2010','2001']}),{c:{...team,equips:[{heroId:'5564',equipId:'2010'},{heroId:'5567',equipId:'2001'}]}},null,null,six);
  strict.deepEqual(eq.assigned.map(g=>[g.temp,g.heroId]),[['2551','5564'],['1562','5567']]);
  const tempoItems={...db,items:[{id:'2013',name:'海妖之怒'},{id:'2041',name:'水银'},{id:'2028',name:'石像鬼石板甲'}]};
  const mid=frame(ocean,[],6,{items:['2013','2041','2028']});
  const earlyGear=off=>P.equipment(tempoItems,mid,{c:team},null,off,six).assigned;
  strict.deepEqual(earlyGear(null).map(g=>[g.equipId,g.receiver]),[['2013','2551'],['2041','2551'],['2028','1550']]);
  strict.deepEqual(earlyGear({remove:'2551'}).map(g=>g.receiver),['1550']);
  const q=guide(field,bench);
  strict.equal(q.path.length,3);
  strict.deepEqual(q.path.map(t=>t.count),[7,8,9]);
  strict.equal(q.transfer.add,'4561');
  const spare=guide(field,bench.concat('2551'));
  strict.equal(spare.path.length,3);
  strict.ok(!spare.path.some(t=>t.remove==='2551'||t.add==='2551'));
  strict.ok(!guide(field,bench.concat('2556')).path.some(t=>t.remove==='2556'||t.add==='2556'));
  strict.match(q.detail,/开法师、R&B/);
  const stable=guide([...ocean,'3554','2553','4561'],['2558']);
  strict.equal(stable.path.length,1);
  strict.equal(stable.transfer.remove,'3554');
  strict.equal(stable.transfer.add,'2558');
  strict.deepEqual(stable.transfer.gain,['安可']);
  const up=guide(ids.slice(0,8),['2553']);
  strict.equal(up.transfer.remove,null);
  strict.equal(up.transfer.count,10);
  for(const more of [{combat:true},{rolling:true},{choices:['1']},{draft:true},read()])strict.ok(!guide(field,bench,9,more).transfer);
  const dirty=frame(field,bench);
  dirty.pieces[2][3]=dirty.pieces[1][3];
  strict.ok(!Season.smeech(db,dirty,team).transfer);
  const sentry=guide(ids,core);
  strict.ok(sentry.met&&!sentry.ready&&!sentry.transfer&&!sentry.recruit.length);
  strict.ok(!guide(ids,core,9,read(true,true)).ready);
  const done=guide(ids,core,9,read(true));
  strict.ok(done.ready&&done.transfer&&core.includes(done.transfer.add)&&done.recruit.includes('7552'));
  strict.ok(!done.recruit.some(id=>ids.includes(id)));
  const nine=core.concat('7552');
  for(const [out,add,traits] of [['5565','5559',['主唱']],['5561','3557',['主唱','爵士乐']]]){
    const partial=nine.map(id=>id===add?out:id);
    const pair=guide(partial,[add]).transfer;
    strict.equal(pair?.add,add);
    strict.equal(pair.remove,out);
    for(const trait of traits)strict.ok(pair.gain.some(name=>name.includes(trait)),trait);
    strict.ok(!guide(partial,[],9,{shop:[add]}).transfer);
  }
  const ten=guide(nine,['3554'],10);
  strict.equal(ten.transfer.add,'3554');
  strict.equal(ten.transfer.remove,null);
  strict.ok(!guide(nine,['3554'],9).transfer);
  const almost=guide([...ocean,'3554','2553','4561'],[],9,{shop:['2558']});
  strict.ok(!almost.transfer&&almost.completion==='2558'&&almost.recruit[0]==='2558');
  strict.ok(!almost.bench.includes('2558')&&!almost.field.includes('2558'));
  const shopFlex=guide(nine,[],10,{shop:['3566','3554']});
  strict.equal(shopFlex.tenth,'3554');
  strict.match(shopFlex.detail,/3迅击鼓手.*3爵士乐/);
  strict.ok(shopFlex.recruit.includes('3554')&&!shopFlex.transfer);
  strict.equal(guide(nine,[],10,{shop:['3566']}).tenth,'3566');
  strict.equal(guide(nine,[],10,{shop:['3566'],economy:{level:10,gold:2}}).tenth,undefined);
  strict.equal(guide(nine,[],10).tenth,undefined);
  strict.equal(guide(nine,['1551'],10).tenth,undefined);
  const stars=frame(nine.concat('3554'),['4568'],10);
  stars.pieces.at(-1)[2]=2;
  const better=Season.smeech(db,stars,team);
  strict.equal(better.tenth,'4568');
  strict.equal(better.transfer.remove,'3554');
  stars.pieces[9][2]=3;
  strict.ok(!Season.smeech(db,stars,team).transfer);
  console.log('PASS • S19 sea opener, unlock planning, one/three changes, reserve, item handoff, confirmation and level 10');
}

{
  const S=require('../ui/synergy');
  const library=require('./smeech.json');
  const db={...library,heroes:[...library.heroes,
    {id:'4558',name:'凯尔',price:4,traits:['五杀乐队','迅击鼓手'],unlock:'7级起;4个不同的【五杀乐队】或【迅击鼓手】弈子。'},
    {id:'4567',name:'亚索',price:4,traits:['真实伤害','舞者'],unlock:'7级起;6独特星级总数的【真实伤害】或【舞者】弈子。'},
    {id:'1553',name:'凯隐',price:1,traits:['心之钢','舞者']},
    {id:'3561',name:'赛娜',price:3,traits:['音乐制作人','真实伤害']},
    {id:'1557',name:'妮蔻',price:1,traits:['安可','K/DA','天才']},
    {id:'locked',name:'未解锁弈子',price:1,traits:['心之钢','安可'],unlock:'8级起;特殊条件'},
    {id:'solo',name:'单人',price:1,traits:['探戈','合奏']}],
    traits:[...library.traits,{name:'五杀乐队',numList:'3|5|7'},{name:'真实伤害',numList:'3|5'},{name:'合奏',numList:'1|2'}]};
  const team=(...ids)=>({compId:'arbitrary',heroes:ids.map((heroId,i)=>({heroId,isCarry:i===0}))});
  const c=team('7552'),other=team('5564','5567');
  const eight=['1550','2550','2555','3552','4561','1562','2558','3554'];
  const board=(field,bench=[],shop=[],extra={})=>{
    const units=field.concat(bench);
    const b={units,shop,traits:{},lock:'arbitrary',economy:{level:9,gold:30},round:'5-2',
      pieces:units.map((id,i)=>[id,i<field.length?null:i-field.length,1,200+i*55,i<field.length?370:650,97]),...extra};
    Object.assign(b,Season.inspect(db,b));return b;
  };
  const view=(b,team=c,watch=[])=>Season.synergies(db,b,team,null,watch);
  const plan=(b,team=c,watch=[])=>Season.smeech(db,b,team,null,view(b,team,watch));
  const hand=board(eight,['4568'],['1559','2553']);
  const copy=JSON.stringify(hand);
  const picked=plan(hand);
  strict.equal(picked.transfer.add,'4568');
  strict.equal(picked.transfer.slot,0);
  strict.equal(picked.transfer.remove,null);
  strict.equal(picked.path.length,1);
  strict.deepEqual(picked.recruit,[]);
  strict.equal(picked.value,8);
  strict.equal(picked.projection.best.cost,0);
  strict.equal(JSON.stringify(hand),copy);
  strict.ok(!plan(hand,other));
  strict.ok(plan({...hand,traitFocus:'7552'},other)?.dynamic);
  strict.equal(Season.synergies({...db,set:18},hand,c),undefined);
  strict.ok(!Season.smeech({...db,set:18},hand,c));
  const next=board(eight,[],['2553','1559','1559','3558']);
  const result=view(next);
  strict.equal(result.best.missing[0],'1559');
  strict.ok(result.best.shelf&&result.best.affordable);
  strict.equal(result.options.filter(x=>x.missing.includes('1559')).length,1);
  const ez=result.options.find(x=>x.missing.includes('2553'));
  strict.equal(ez.value,10);
  strict.deepEqual(ez.breakpoints.find(t=>t.name==='安可').partners,['2558','2553']);
  strict.ok(!result.options.some(o=>o.missing.includes('locked')));
  strict.ok(!plan(next).transfer&&!plan(next).path.length&&!next.units.includes('1559'));
  strict.deepEqual(plan(next).recruit,['1559']);
  const paid=board(eight,[],['4568']);
  strict.equal(plan(paid).completion,'4568');
  for(const gold of [undefined,null,0,3]){
    const poor=board(eight,[],['4568'],{economy:{level:9,gold}});
    strict.ok(!view(poor).best.affordable&&!plan(poor).focus.shopHero);
    strict.doesNotMatch(plan(poor).step,/拿下|先留|先买/);
  }
  const packed=board(eight,Array(9).fill('1563'),['4568']);
  strict.ok(!plan(packed).recruit.length&&!view(packed).best.fits);
  strict.match(plan(packed).step,/空间不足/);
  const two=board(eight.slice(0,7),[],['2553','3554']);
  strict.equal(view(two).best.missing.length,2);
  strict.ok(view(two).best.complete&&!plan(two).transfer&&!plan(two).recruit.length);
  const almost=board(eight.slice(0,7),['3554'],['2553']);
  strict.equal(view(almost).current,6);
  strict.equal(view(almost).heldMax,8);
  strict.deepEqual(view(almost).hand.adds,['3554']);
  strict.ok(!view(almost).hand.complete&&!plan(almost).transfer&&plan(almost).completion==='2553');
  strict.equal(view(next).heldMax,8);
  const mixed=view(board(eight.slice(0,7),[],['3554']));
  strict.match(mixed.hint,/本店 · 巴德，待找 · /);
  const preview=board(eight,['4568'],[],{economy:{level:8,gold:40}});
  strict.equal(view(preview).needLevel,9);
  strict.ok(view(preview).best.complete&&!plan(preview));
  const duplicate=board(eight,['4568','4568']);
  strict.ok(!plan(duplicate).transfer);
  const unknown=board(eight,['4568']);
  unknown.pieces[0][5]=42;
  strict.ok(!view(unknown).safe&&!plan(unknown).transfer);
  const misread=board(eight,['4568']);
  misread.pieces.at(-1)[2]=null;
  strict.ok(!plan(misread).transfer);
  const atCap=board(eight.concat('1563'),['4568']);
  strict.equal(plan(atCap).transfer.remove,'1563');
  strict.ok(!plan(atCap,c,['1563']).path.some(t=>t.remove==='1563'));
  {
    const Q=require('../ui/smeech'),P=require('../ui/playbook');
    const returning=Q.returns();
    const observe=(b,roster=c,watched=[])=>returning.observe(db,b,roster,plan(b,roster,watched),null,watched);
    const shop=board(eight.concat('1563'),[],['4568'],{choices:[]});
    const q=plan(shop),price=4;
    const turn={b:shop,quest:q,r:{offer:E.shopOffer([{heroId:'4568',heroName:'永恩',price}],30)}};
    const cue=Q.overlay(turn);
    strict.equal(cue.kind,'draw');
    strict.equal(cue.id,'4568');
    strict.ok(cue.buy&&cue.board.includes('4568')&&!cue.board.includes('1563')&&!q.transfer);
    strict.ok(result.singles.includes('4568')&&result.singles.includes('2553')&&result.singles.includes('1559'));
    strict.equal(Q.overlay({...turn,b:{...shop,combat:true}}),undefined);
    const mark={kind:'shop',id:'4568'};
    const checked={...turn,play:{tempo:{},gear:{assigned:[]}},context:{buyable:['4568']}};
    strict.deepEqual(P.checkedMark({...db,items:[]},checked,mark),mark);
    strict.ok(!P.checkedMark({...db,items:[]},checked,{...mark,slot:3}));
    strict.ok(!P.checkedMark({...db,items:[]},{...checked,b:{...shop,shop:[]}},mark));
    strict.ok(!P.checkedMark({...db,items:[]},{...checked,b:{...shop,economy:{level:9,gold:1}}},mark));
    strict.ok(!observe(shop)&&!observe(atCap));
    const waiting=board(eight.concat('4568'),['1563'],[],{readings:{'7552':{source:'panel',current:9,total:9,done:false}}});
    const pending=plan(waiting);
    strict.ok(pending.met&&!pending.ready&&!returning.observe(db,waiting,c,pending,null,[]));
    strict.ok(pending.returnHint.includes('吉格斯')&&pending.keep.includes('1563'));
    const back=board(eight.concat('4568'),['1563'],[],{confirmed:['7552']});
    const move=observe(back);
    strict.ok(move.ready&&move.recovery&&move.transfer.add==='1563'&&move.transfer.remove==='4568');
    strict.deepEqual(move.proof,{level:9,before:eight.concat('1563').map(id=>[id,1]),path:[['4568','1563',1]]});
    const restored={b:{...back,choices:[]},quest:move,r:{c},play:{transfer:move.transfer,tempo:{},gear:{assigned:[]}}};
    strict.deepEqual(P.boardMarks({...db,items:[]},restored),[{kind:'deploy',id:'1563',off:'4568'}]);
    strict.ok(!P.hudPlan({...db,items:[]},restored,'先留钱，不刷新')?.change);
    strict.deepEqual(P.hudPlan({...db,items:[]},restored,move.step)?.change,{add:'1563',off:'4568',slot:1});
    strict.deepEqual(Q.overlay({b:back,quest:move},{change:{add:'1563',off:'4568',slot:1}}),
      {kind:'return',confirmed:true,original:true});
    const promoted=structuredClone(back);
    promoted.pieces[8][2]=3;
    strict.ok(!observe(promoted)&&!observe(back,c,['4568']));
    strict.ok(!observe({...back,combat:true})&&!observe({...back,rolling:true}));
    const missing=board(eight.concat('4568'),[],[],{confirmed:['7552']});
    strict.ok(!observe(missing));
    const moved=structuredClone(back);moved.pieces.at(-1)[1]=7;
    strict.equal(observe(moved).transfer.slot,7);
    strict.ok(!observe(board(eight.concat('1563'),['4568'],[],{confirmed:['7552']})));
    strict.ok(!observe(back));
    observe(shop);
    strict.deepEqual(observe(back)?.proof,move.proof,'buy and swap between two reads');
    returning.clear();strict.ok(!observe(back),'reset releases the old plan');
    observe(atCap);strict.ok(!observe(back,other)&&!observe(back),'new roster cannot inherit a swap');
    observe(atCap);strict.ok(!observe(board(eight.slice(1).concat('4568','1559'),['1563'],[],{confirmed:['7552']})));
    const squad=team('5564','7552');
    const free=board(eight,['4568']),filled=board(eight.concat('4568'),['5564'],[],{confirmed:['7552']});
    strict.equal(plan(free,squad).transfer.remove,null);
    observe(free,squad);
    strict.ok(!observe(missing,squad),'no replacement when the bench is empty');
    const finish=observe(filled,squad);
    strict.ok(finish.recovery&&!finish.original&&finish.transfer.remove==='4568'&&finish.transfer.add==='5564');
    const change={add:'5564',off:'4568',slot:1};
    strict.deepEqual(Q.overlay({b:filled,quest:finish},{change}),{kind:'return',confirmed:true,original:false});
    strict.ok(!Q.overlay({b:filled,quest:{...finish,tenth:'5564'}},{change}),'level 10 fill is not a return');
    strict.ok(!observe({...filled,shop:['7552']},squad),'prioritize Smeech in the shop');
    const stronger=structuredClone(filled);
    stronger.pieces[8][2]=2;
    strict.ok(!observe(stronger,squad),'an unrelated weaker card cannot replace the helper');
    strict.ok(!observe(board(eight.concat('5564'),['4568'],[],{confirmed:['7552']}),squad));
    strict.ok(!observe(filled,squad),'a completed replacement cannot be replayed');
    returning.clear();observe(paid,squad);
    strict.equal(observe(filled,squad)?.transfer.add,'5564','fast buy to empty spot');
    console.log('PASS • AI pinned coach, conditional shelf, verified returns and scoped shop marks');
  }
  atCap.pieces[8][2]=3;
  strict.ok(!plan(atCap).path.some(t=>t.remove==='1563'));
  const panel=n=>({readings:{'7552':{current:n,total:9,source:'panel',done:false}}});
  const wait=board(eight,['4568'],[],panel(9));
  strict.ok(plan(wait).met&&!plan(wait).transfer&&!plan(wait).ready&&!view(wait).best);
  const dispute=board(eight.concat('4568'),[],[],panel(6));
  strict.ok(view(dispute).conflict&&!plan(dispute).transfer&&!plan(dispute).met);
  strict.match(plan(dispute).detail,/任务栏 6/);
  const partial=board(eight,['4568'],['1559'],panel(6));
  strict.ok(!plan(partial).transfer&&!plan(partial).recruit.length&&!view(partial).best);
  partial.tasks['7552'].reading.stale=true;
  strict.equal(plan(partial).transfer.add,'4568');
  strict.ok(plan(board(eight,['4568'],[],panel(8))).transfer);
  strict.ok(!plan(board(eight,[],[],{confirmed:['7552']})));
  for(const extra of [{combat:true},{rolling:true},{choices:['1']},{draft:true}]){
    const b={...hand,...extra};
    strict.ok(!view(b)&&!plan(b).transfer);
  }
  strict.deepEqual(S.activeTraits(db,['solo','solo','1559','4561']),['R&B','心之钢']);
  strict.deepEqual(S.activeTraits(db,['1557','3559','3559'],{'1557':2}),['K/DA']);
  const kayle=team('4558');
  const four=view(board(['1562','3554','2556'],['3566'],['1563']),kayle);
  strict.equal(four.current,3);
  strict.ok(four.best.complete&&four.best.adds[0]==='3566');
  const yasuo=team('4567');
  const stars=board(['4568','1553'],['3566'],['3561']);
  stars.pieces[0][2]=2;stars.pieces[2][2]=3;
  const six=view(stars,yasuo);
  strict.equal(six.current,3);
  strict.equal(six.best.value,6);
  strict.equal(six.unit,'星');
  strict.deepEqual(six.best.adds,['3566']);
  const both=team('4558','4567');
  const goals=view(stars,both);
  strict.equal(goals.goal,'4567');
  strict.equal(goals.others[0].goal,'4558');
  strict.ok(!goals.others[0].best?.complete);
  const unread=board(['4568','1553'],['3566']);
  unread.pieces[0][2]=null;
  Object.assign(unread,Season.inspect(db,unread));
  strict.equal(unread.tasks['4567'].progress,'至少 2/6 星');
  strict.ok(!view(unread,yasuo).safe&&!view(unread,yasuo).best);
  unread.pieces[0][5]=24;
  strict.equal(Season.inspect(db,unread).tasks['4567'].progress,'1/6 星');
  strict.equal(view({...stars,traitFocus:'7552'},both).goal,'7552');
  strict.equal(view({...stars,traitFocus:'7552'},both).others.length,2);
  const pinnedStars=view({...stars,traitFocus:'4567'},other);
  strict.equal(pinnedStars.goal,'4567');
  strict.equal(view({...hand,traitFocus:'4567'},c).goal,'7552','required special route stays coherent');
  const heldHint=S.reminder(db,stars,pinnedStars,stars.tasks['4567']);
  const aligned={add:'3566',off:'',slot:1};
  strict.ok(S.matchesChange(pinnedStars,stars.tasks['4567'],aligned));
  for(const wrong of [{add:'3561'},{off:'1553'},{slot:3}]){
    strict.ok(!S.matchesChange(pinnedStars,stars.tasks['4567'],{...aligned,...wrong}));
  }
  strict.ok(heldHint.step.includes('备战席 1')&&heldHint.step.includes('佛耶戈')&&heldHint.why.includes('6 星'));
  strict.ok(!S.reminder(db,{...stars,combat:true},pinnedStars,stars.tasks['4567']));
  strict.ok(!S.reminder(db,{...stars,pieces:stars.pieces.slice(0,2)},pinnedStars,stars.tasks['4567']));
  const one=board(['4568','1553'],[],['3566']);
  one.pieces[0][2]=3;one.pieces[1][2]=2;
  const oneMore=view(one,yasuo);
  const shelf=S.reminder(db,one,oneMore,one.tasks['4567']);
  strict.ok(shelf.step.startsWith('留意')&&shelf.shopHero==='3566'&&!one.units.includes('3566'));
  strict.ok(!S.reminder(db,{...one,shop:[]},oneMore,one.tasks['4567']).shopHero);
  const beforeNearby=JSON.stringify(stars);
  const nearby=S.nearby(db,stars,other,null,[],view(stars,other));
  strict.equal(nearby.find(t=>t.goal==='4567').best.adds[0],'3566');
  strict.ok(!S.nearby(db,stars,both,null,[],goals).some(t=>t.goal==='4567'));
  strict.equal(JSON.stringify(stars),beforeNearby);
  for(const b of [board(['4568','1553'],[],['3566']),board(['4568','1553'],['3566'],[],{economy:{level:6,gold:50}})]){
    b.pieces.forEach(p=>p[2]=2);
    strict.ok(!S.nearby(db,b,other,null,[],view(b,other)).some(t=>t.goal==='4567'));
  }
  const nineNear=S.nearby(db,hand,other,null,[],view(hand,other)).find(t=>t.goal==='7552');
  strict.ok(nineNear.best.complete&&!nineNear.best.missing.length&&!plan(hand,other));
  const pinned=board(eight,[],['1559'],{lock:'other'});
  const bad={...db,heroes:db.heroes.map(h=>h.id==='1550'?{...h,name:'同 ID 其他弈子'}:h)};
  const imported={...team('4569','3566','3558','2556','4554','1551','5565','5567','5564'),imported:true,compId:'imported'};
  strict.ok(!Season.smeech(bad,{...pinned,lock:'imported'},imported));
  const ordinary=view(board(['1562','2558'],['3554']),team('3554','2558'));
  strict.deepEqual(ordinary.best.gain,['迅击鼓手','爵士乐']);
  strict.ok(!ordinary.goal&&!ordinary.best.missing.length);
  const nonMember=view(board(['1562','2558'],['3554'],['1559']),team('1559'));
  strict.deepEqual(nonMember.best.adds,['3554']);
  const search=S.analyze(db,next,other).byTrait;
  const encore=search.find(t=>t.name==='安可');
  strict.deepEqual([encore.was,encore.next,encore.opening],[1,2,true]);
  strict.ok(encore.picks.some(p=>p.id==='2553'&&p.source===1&&p.delta.includes('心之钢')));
  strict.ok(!search.some(t=>t.picks.some(p=>p.id==='locked'||p.id==='solo')));
  strict.equal(search.find(t=>t.name==='爵士乐').opening,false);
  const pinnedTier=board(['1562','2558','3554'],[],[],{economy:{level:3,gold:10}});
  const gated=S.analyze({...db,version:'19.2d'},pinnedTier,other);
  strict.ok(!gated.byTrait.some(t=>t.picks.some(p=>db.heroes.find(h=>h.id===p.id).price>2)));
  strict.equal(S.analyze(db,pinnedTier,other,null,pinnedTier.units).byTrait.length,0);
  const routes=S.analyze(db,board(['1562','2558'],['3554'],[],{economy:{level:2,gold:2}}),other).byTrait;
  for(const [trait,id] of [['爵士乐','1562'],['迅击鼓手','2558']]){
    const alternatives=routes.find(t=>t.name===trait).picks.filter(p=>p.id==='3554');
    strict.equal(alternatives.length,1);
    strict.equal(alternatives[0].remove,id);
  }
  const uncertain=board(eight,[],['4568']);
  uncertain.pieces.push(['4568',3,1,100,650,66]);
  strict.ok(!view(uncertain).options.some(o=>o.missing.includes('4568')));
  // Independent oracle. Score complete boards from scratch, including
  // combinations where no individual swap improves the starting count.
  const cards=Object.fromEntries(db.heroes.map(h=>[h.id,h]));
  const active=(ids,ranks)=>db.traits.filter(t=>{
    if(t.name==='合奏'||t.numList==='1')return false;
    let n=0;
    for(const id of ids)if(cards[id].traits?.includes(t.name))n+=t.name==='K/DA'?ranks[id]||1:1;
    return n>=Number(t.numList.split('|')[0]);
  }).length;
  let seed=71,solutions=0;
  const roll=()=>((seed=Math.imul(seed,1664525)+1013904223>>>0)/4294967296);
  for(let k=0;k<40;k++){
    const pool=Array.from(new Set(eight.concat(['1563','1559','3558','4568','2553','1557','3559','2556','5565','4559','5559'])))
      .map(id=>[roll(),id]).sort((a,b)=>a[0]-b[0]).map(p=>p[1]);
    const field=pool.slice(0,9),off=pool.slice(9,13),held=field.concat(off);
    const b=board(field,off);
    const ranks=Object.fromEntries(b.pieces.map(p=>[p[0],p[2]=roll()<.32?2:1]));
    const projected=view(b);
    strict.equal(projected.current,active(field,ranks));
    for(const row of projected.options)strict.equal(row.value,active(row.ids,ranks));
    if(projected.current>=9)continue;
    let min=Infinity;
    const visit=(ids,at,changes)=>{
      if(changes>=min)return;
      if(ids.length===9){
        if(active(ids,ranks)>=9)min=changes;
        return;
      }
      for(let i=at;i<=held.length-9+ids.length;i++)visit(ids.concat(held[i]),i+1,changes+Number(i>=9));
    };
    visit([],0,0);
    const route=plan(b);
    strict.equal(route.path.length,Number.isFinite(min)?min:0);
    if(route.path.length){
      solutions++;
      const after=field.slice();
      for(const m of route.path){
        strict.ok(off.includes(m.add)&&field.includes(m.remove));
        after[after.indexOf(m.remove)]=m.add;
        strict.equal(m.count,active(after,ranks));
      }
      strict.ok(active(after,ranks)>=9);
    }
  }
  strict.ok(solutions>=5);
  console.log('PASS • trait lookup, shared shop odds, unavailable draws, protected positions and current alternatives');
  console.log('PASS • trait previews, one/two draws, bench vs shop, unknowns, level gates and different unlock counters');
}
