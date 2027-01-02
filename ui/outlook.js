'use strict';
// Player-facing, conditional comparisons. No projected gold, roster or action
// flows back to the reader, agent tools, purchase permissions or native marks.
(function(root){
  const E=typeof module==='object'?require('./engine'):root.Engine;
  const T=typeof module==='object'?require('./tempo'):root.Tempo;
  const Rules=typeof module==='object'?require('./season-rules'):root.SeasonRules;
  const known=(n,min,max)=>Number.isInteger(n)&&n>=min&&n<=max;
  const short=s=>[...s].length<=26?s:'';
  const tierName=f=>f.tier?f.tier.count+' '+f.tier.name:'';
  const income=(money,cap)=>Math.floor(Math.min(money,cap)/10);

  // Only a priced wait with a named next-level fill has a useful condition
  // to revisit. A generic AI hold does not promise to level at this balance.
  function waiting({b,play,outlook},view){
    const c=play.tempo.compare,up=c?.upgrade,fill=c?.fill,pace=view?.hud?.pace;
    if(!outlook?.insight||view?.brief?.insight!==outlook.insight||view.manual||b.streakManual||b.previewOnly||
      !known(b.economy.timer,9,90)||b.shopComplete!==true||b.economy.levelHeld||
      c?.chosen!=='hold'||!up?.gap||!fill?.tier||!known(up.floor,1,999)||
      pace?.kind!=='level'||pace.now!==false||pace.level!==up.level||
      pace.at!==up.threshold||pace.fill!==fill.id||b.funds.protect)return;
    return {round:b.round,hp:b.economy.hp,gold:b.economy.gold,level:up.level,
      fill:fill.id,floor:up.floor,cost:up.cost,cap:b.funds.cap};
  }

  function build(db,{b,r,play,route,quest,swap},previous){
    const {economy:e,funds}=b,{gold,hp,level,timer}=e;
    const {tempo:t,timing}=play,{situation:s}=route;
    if(!s||b.replay||b.opponent||!T.turn(b.round)||!known(gold,0,999)||!known(hp,1,100)||!known(level,1,10)||
      !known(timer,5,90)||e.levelHeld||b.shopComplete!==true||b.combat||b.rolling||b.draft||
      b.choices.some(Boolean)||quest||swap||r.offer||b.traitFocus||funds.checking||
      play.sell||play.transfer||play.equip||t.unclear||t.late||t.purchase||
      play.immediate!==t.action&&play.immediate!==t.focus)return;
    const price=T.levelCost(e.xp,funds);
    const hero=id=>db.heroes.find(h=>h.id===id);
    const fill=t.compare?.fill||t.fill||route.fill;
    const slot=fill&&b.pieces.find(p=>p[1]===fill.slot);
    const ready=slot&&slot[0]===fill.id&&E.verifiedStar(slot,b)===fill.star&&
      b.pieces.filter(p=>p[0]===fill.id).length===1&&s.count===level&&s.known===level&&
      fill.level===level+1&&hero(fill.id)?.name;
    const upgrade=t.compare?.upgrade||t.upgrade;
    const priced=price!=null&&upgrade?.level===level+1&&price===upgrade.cost&&
      upgrade.left===gold-price&&upgrade.threshold===price+upgrade.floor;
    const point=T.checkpoint(b.round);
    const pressure=s.damage>=12?'上轮掉了 '+s.damage+' 血。':s.low?'只剩 '+hp+' 血。':
      s.behind?'看过的 '+s.boards+' 家里，'+s.behind+' 家人口或星级领先。':
      Math.abs(s.streak)>=2?(b.streakManual?'补记了 ':'现在有 ')+Math.abs(s.streak)+(s.streak>0?' 连胜。':' 连败。'):'';
    const roll=t.compare?.roll||t.roll;
    const target=hero(roll?.id||t.reservePair);
    const merge=target&&E.mergeStar(b,target.id);
    const role=target&&route.plan?.front?.heroId===target.id?'前排':
      target&&route.plan?.lead?.heroId===target.id?'主力':'';
    const pair=merge?role+target.name+'再来一张就能合 '+merge+' 星':'';
    const gain=ready&&tierName(fill);
    const chance=ready&&('升 '+fill.level+' 补'+ready+(gain?'能开 '+gain:'，场上能多一人'));
    const source=ready&&('备战席第 '+(fill.slot+1)+' 格有'+ready+'，升 '+fill.level+' 后'+
      (gain?'补上就能开 '+gain:'可以直接上场')+'。');
    const retest='下一场若掉 12 血或更多，先看能否马上补强。';
    const branch=(insight,why,compare,next)=>({insight:short(insight),why,compare,next});
    const prior=ready&&priced&&t.compare&&previous&&timer>=9&&!b.streakManual&&!b.previewOnly&&!funds.protect&&
      T.age(b.round,previous.round)===1&&s.damageRound===previous.round&&previous.level===upgrade.level&&previous.fill===fill.id&&
      previous.cap===funds.cap&&known(previous.hp,hp,100)&&s.damage===previous.hp-hp&&
      previous.gold<previous.cost+previous.floor?previous:null;
    // Reconsider the earlier plan only when the old threshold really changed
    // the choice. Never claim that the player followed it or lost to a unit.
    function reconsider(action){
      if(!prior)return pressure;
      if((s.damage>=12||hp<=35&&prior.hp>35)&&upgrade.left<prior.floor){
        const change=s.damage>=12?'掉了 '+s.damage+' 血':'只剩 '+hp+' 血';
        return '上轮打算升完留 '+prior.floor+' 金。这轮'+change+'，'+
          (action==='roll'?'改找第三张稳血。':'先补战力。');
      }
      if(action==='level'&&!pressure&&upgrade.left>=prior.floor){
        if(price<prior.cost)
          return '上轮先等，升级费从 '+prior.cost+' 金降到 '+price+' 金。';
        if(gold>prior.gold&&price===prior.cost)
          return '上轮想升完留 '+prior.floor+' 金，还差 '+(prior.cost+prior.floor-prior.gold)+' 金。这轮够了。';
      }
      return pressure;
    }

    if(funds.protect&&(gold<funds.protect||t.guarding)){
      if(t.guarding&&price==null)return;
      const keep=funds.protect,delta=keep-gold;
      const reward=T.reward(keep,keep)-T.reward(gold,keep);
      const why=delta>0?funds.name+'还差 '+delta+' 金。回合开始时有 '+keep+' 金，比现在多 '+reward+' 次永久刷新。':
        '现在只有 '+(-delta)+' 金可以动用，升一级还要 '+price+' 金。';
      const compare=price!=null&&level<10&&gold>=price?
        '现在升级会剩 '+(gold-price)+' 金，低于 '+keep+' 金保留线。':'投资按回合开始时的余额结算。';
      const next=ready&&price!=null?
        '如果'+(point?' '+point+' ':'到时')+'升 '+(level+1)+' 还要 '+price+' 金，攒够 '+(keep+price)+' 金再考虑上'+ready+'。':
        '如果有超过 '+keep+' 金的部分，等经验和补位看清再算能花多少。';
      return branch(delta>0?'再存 '+delta+' 金，投资到顶':'只剩 '+(-delta)+' 金可动用',why,compare,next);
    }
    const shortBuy=t.reservePair&&timing.hold||!t.roll?.max&&t.roll?.threshold>gold;
    if(shortBuy&&pair&&!b.shop.includes(target.id)&&known(target.price,1,5)&&gold<funds.protect+target.price+2){
      const spendable=gold-funds.protect,cost=target.price;
      const why=pressure+pair+'。'+(funds.protect?'扣掉投资要留的 '+funds.protect+' 金，':'')+
        (spendable<cost?'买一张还差 '+(cost-spendable)+' 金。':
          spendable===cost?'手里刚好够买一张。':'买一张后还能用 1 金。');
      const compare=spendable>=2?'付费刷一次就只剩 '+(spendable-2)+' 金可用，刷到也买不起。':
        '刷一次还要买一张，至少得有 '+(funds.protect+2+cost)+' 金。';
      return branch('先给'+target.name+'留 '+cost+' 金',why,compare,
        '如果商店自己刷出'+target.name+'，再看余额够不够合星。');
    }
    if(t.roll?.max&&target&&timing.id===target.id&&timing.max===t.roll.max){
      const {keep,max}=t.roll,fee=gold-keep;
      if(!known(max,1,5)||fee!==2*max||!known(target.price,1,5)||keep-target.price<funds.protect||
        t.roll.star!==(merge||0)||b.shop.includes(target.id))return;
      const trigger=pair||('最多花 '+fee+' 金找'+target.name);
      const gap=priced&&ready?Math.max(0,upgrade.threshold-keep):0;
      // A scout seeing this card is not proof that the player is committed
      // to the same lineup. Never join a separate rivalry score to the sighting.
      const seen=b.rivals?.some(row=>row?.inferred===true&&row.method==='画面推测'&&
        T.age(b.round,row.observed)<4&&row.units?.includes(target.id)&&known(row.copies?.[target.id],1,27));
      const outside=seen?'侦察时见过'+target.name+'。':'';
      const left=keep-target.price;
      const why=(merge===2?reconsider('roll'):pressure)+(merge===2?'手里有两张一星'+target.name+'。':trigger+'。')+
        '如果刷 '+max+' 次后见到目标，按 '+target.price+' 金预留买牌钱，还剩 '+left+' 金。';
      const compare=t.roll.pairReserve&&income(gold,funds.cap)>income(left,funds.cap)?
        '买完少 1 金利息，换一次让场上'+target.name+'合两星的机会。':
        gap?'空刷到 '+keep+' 金。升 '+(level+1)+' 后留 '+upgrade.floor+' 金'+
        (upgrade.gap?'的缺口从 '+upgrade.gap+' 金变成 ':'还差 ')+gap+' 金。':
        priced&&ready?'就算没出，剩下的 '+keep+' 金也够升 '+fill.level+' 补'+ready+'。':
        funds.cap&&income(gold,funds.cap)>income(left,funds.cap)?
          '如果花足这笔钱，会少 '+(income(gold,funds.cap)-income(left,funds.cap))+' 金利息。':'';
      return branch(pair||pressure.replace(/。$/,'')||trigger,why,outside+compare,
        '如果刷到'+target.name+'就停，'+(merge?'先看能否合星。':'先看能否买下。')+'没出就守住 '+keep+' 金。');
    }
    if(t.compare&&(!ready||!priced))return;
    if(t.compare?.chosen==='hold'){
      const gap=upgrade.gap,loss=income(gold,funds.cap)-income(upgrade.left,funds.cap);
      const why=pressure+chance+'。现在升要花 '+price+' 金，剩 '+upgrade.left+' 金'+
        (loss?'，会少 '+loss+' 金利息。':'。');
      const compare=pair?pair+'。先等就要用现在的'+(role==='前排'?'前排':'阵容')+'打这轮。':
        gap?'按当前经验，升完还想留 '+upgrade.floor+' 金，手里就得有 '+upgrade.threshold+' 金。':
          '再等一轮能保留 '+price+' 金，也要少上一人。';
      const next=pair?'如果先来'+target.name+'，就看能否花 '+target.price+' 金合星。'+(hp>12&&!s.danger?retest:''):
        '如果新经验让升级费降下来，先看'+ready+'还在不在。';
      return branch(gap?'还差 '+gap+' 金，升后能留 '+upgrade.floor+' 金':
        '这轮先留 '+gold+' 金，暂缓升级',why,compare,next);
    }
    // Only explain a rejected swap for the very same next-level fill. The
    // rejected unit remains on the board and cannot become a removal hint.
    const lost=ready&&play.move?.tradeoffs?.filter(x=>x.id===fill.id&&x.slot===fill.slot&&
      x.star===fill.star&&b.pieces.some(p=>p[1]==null&&p[0]===x.off&&E.verifiedStar(p,b)===x.star))
      .sort((a,c)=>c.losses.length-a.losses.length)[0];
    const off=lost&&hero(lost.off)?.name;
    const preserving=off&&lost.losses.slice(0,2).map(x=>x.at+' '+x.trait).join('、');
    const trade=preserving&&('现在用'+ready+'换下'+off+'，会丢掉 '+preserving+'。'+
      (lost.partial?lost.partial.trait+'从 '+lost.partial.from+' 到 '+lost.partial.to+
        '，要 '+lost.partial.at+' '+Rules.traitUnit(db,lost.partial.trait)+'才升档。':''));
    if(ready&&priced&&timing.level&&upgrade.gap===0){
      const now=income(gold,funds.cap)-income(upgrade.left,funds.cap);
      const after=upgrade.left-2;
      const loss=income(upgrade.left,funds.cap)-income(after,funds.cap);
      const skip=after>=funds.protect&&roll?.max&&loss>0;
      const why=reconsider('level')+source+
        (funds.cap>0?(now?'会少 '+now+' 金利息。':'升完剩 '+upgrade.left+' 金，利息不变。'):'');
      const compare=skip?'如果先空刷一次再升，就只剩 '+after+' 金，还会少 '+loss+' 金利息。':
        pair?'如果等'+target.name+'合星，还要看下一家商店。补'+ready+'用的是手里的牌。':
        '如果这轮继续等，就多留 '+price+' 金，场上仍是 '+level+' 人。';
      return branch(trade?'留'+off+'能保住 '+preserving:skip?'先空刷再升会少 '+loss+' 金利息':chance,
        why,trade||compare,'如果升到 '+(level+1)+' 且还有空位，'+(trade?'留着'+off+'，再上'+ready+'。':
          '再上'+ready+'。补位变了就重算。'));
    }
    if(ready&&priced&&t.checkpoint&&t.checkpoint.round===point){
      const {round:at,mode}=t.checkpoint;
      const loss=income(gold,funds.cap)-income(upgrade.left,funds.cap);
      const cost=upgrade.left<0?'按现在的经验，升 '+fill.level+' 还差 '+(-upgrade.left)+' 金。':
        '现在花 '+price+' 金就剩 '+upgrade.left+' 金'+(loss?'，少 '+loss+' 金利息。':'。');
      const wait=t.saving>gold?'等到 '+t.saving+' 金能多一档利息。':'';
      const next=s.losing?'如果这轮掉了 12 血或更多，'+at+' 先看补'+ready+'能否稳住。':
        s.streak>=2?'如果 '+at+' 仍连胜，按新经验算能否补'+ready+'保连胜。连胜断了就先看掉血。':
        '如果 '+at+' 升级便宜了，再看多上'+ready+'要少吃多少利息。';
      const cue=mode==='wait'?at+' 再算升 '+fill.level+' 的费用':chance;
      return branch(trade?'先留'+off+'，保住 '+preserving:cue,
        pressure+source+cost,trade||(mode==='wait'?wait:''),next);
    }
    if(!t.roll?.max&&t.roll?.threshold&&target&&pair&&t.roll.threshold>gold){
      const reserve=target.price+2;
      if(t.roll.threshold>reserve&&t.roll.threshold>=reserve+funds.protect){
        const floor=t.roll.threshold-reserve;
        return branch(pair,pressure+pair+'。现在还不够按计划边刷边买。',
          '花 2 金刷新，再花 '+target.price+' 金买一张。留 '+floor+' 金要先攒到 '+t.roll.threshold+' 金。',
          '如果自然刷到'+target.name+'，就能省下刷新费，先按这家商店算合星。');
      }
    }
    if(t.saving>gold&&t.saving<=funds.cap&&t.saving%10===0){
      const gap=t.saving-gold;
      const condition=s.losing&&hp>12?retest:
        '如果先来能合星的牌，按新商店重算，别为了利息错过补强。';
      return branch('再留 '+gap+' 金多一档利息',pressure+'还差 '+gap+' 金到下一档利息。',
        priced&&upgrade.gap?'按当前经验，升 '+upgrade.level+' 留 '+upgrade.floor+' 金还差 '+upgrade.gap+' 金。':'',condition);
    }
  }
  if(typeof module==='object')module.exports={build,waiting};else root.Outlook={build,waiting};
})(globalThis);
