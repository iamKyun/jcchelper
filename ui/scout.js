'use strict';
// Ask about one visible card, never infer a player's identity. The answers are
// local hints only. They cannot change a lock, a spending plan or the card pool.
(function(root){
  const T=typeof module==='object'?require('./tempo'):root.Tempo;
  const E=typeof module==='object'?require('./engine'):root.Engine;

  function proposed(plan,{live,seconds,manual,priority,enabled,returning,seen,fixed}){
    if(!plan||!enabled||!live||manual||priority||!Number.isInteger(seconds)||seconds<(returning?5:12)||seconds>90)return null;
    const {b,r,route,play,choice,quest,swap}=plan,{level,levelHeld,gold,hp}=b.economy;
    const {tempo}=play,team=route.plan;
    if(!b.lock&&!fixed&&b.main!==r.c.compId||!T.turn(b.round)||!/^([3-9]|10)-[12356]$/.test(b.round)||
      !Number.isInteger(level)||levelHeld||!(level>=5&&level<=10)||!Number.isInteger(hp)||
      !Number.isInteger(gold)||gold<0||!(hp>35&&hp<=100)||team.urgent||route.situation?.danger||
      b.draft||b.combat||b.rolling||b.shopComplete!==true||b.choices.some(Boolean)||
      b.funds?.checking||gold<b.funds?.protect||b.traitFocus||r.offer||swap||choice||play.transfer||
      quest&&!quest.ready||play.sell||play.equip||play.missionId||play.gear?.assigned?.some(g=>g.receiver)||
      tempo.unclear||tempo.late||tempo.rush||tempo.bank||tempo.guarding||tempo.purchase||tempo.roll?.max||
      tempo.roll?.stopped||tempo.upgrade?.gap===0||tempo.checkpoint?.mode==='push')return null;

    // Only ask if the answer can switch the priority between two pieces
    // actually on our board. A late pair, a ready merge or a known rival is
    // already enough information. A lineup's suggested position is just a
    // place to look, not an observation of the opponent's deployment.
    const target=team.focus||team.lead,id=target?.heroId,card=team.byId.get(id);
    const chasing=target?.heroStarNum===3;
    // A single enemy two-star is common for cheap units. Do not advise
    // changing a reroll plan on that alone or add anonymous boards together.
    const required=target?.price<=3?3:2;
    if(!card?.certain||!card.allowed||!card.needed||card.contested||card.merge||card.seen||
      !Number.isInteger(target.price)||target.price<1||target.price>5||
      !returning&&seen?.observed===b.round&&seen.stars.some(p=>p.id===id&&p.star>=required)||
      !/^[1-9]\d{0,9}$/.test(id)||b.shop.includes(id)||
      (chasing?card.copies<3||card.copies>=6:target.price<4||card.copies!==1))return null;
    const field=h=>b.pieces.find(p=>p[0]===h.heroId&&p[1]==null&&E.verifiedStar(p,b));
    if(!field(target))return null;
    const backup=[team.lead,team.support,team.front].find(h=>{
      if(!h||h.heroId===id||b.shop.includes(h.heroId)||!h.price||h.price>5)return false;
      const other=team.byId.get(h.heroId);
      return other?.certain&&other.allowed&&!other.contested&&field(h);
    });
    if(!backup)return null;
    const alt=backup.heroId,ready=field(backup)[2]>=2;
    const hint=/^[12],/.test(target.position)?'前排':/^[34],/.test(target.position)?'后排':'场上';
    const key=JSON.stringify([b.round,r.c.compId,b.lock,b.goal,id,alt,chasing,ready,required]);
    return {round:b.round,key,id,alt,ready,hint,chasing,required};
  }

  function text(q,heroes){
    const name=heroes[q.id]?.name,alt=heroes[q.alt]?.name;
    if(!name||!alt)return null;
    const backup=q.ready?'先靠'+alt+'过渡':'先补'+alt+'到两星';
    const original=q.chasing?'追三':'升星';
    const check=q.required===3?'三星':'两星';
    const conditional=q.chasing?'等自然来牌再追三':'等来牌再补'+name;
    if(!q.returned)return {title:'看对手'+q.hint+'，有'+check+name+'吗？',
      detail:'有空切到对手棋盘，等看清星级再切回。如果有，'+backup+'，'+conditional+'。'};
    if(!q.star)return {title:'没看清'+name+'，先按原计划',
      detail:'这次没确认对手有'+check+name+'。先保留'+name+original+'的方向。'};
    const rank=['','一星','两星','三星'][q.star];
    const seen='见到'+rank+name;
    if(q.star<q.required)return {title:seen+'，先按原计划',
      detail:'刚看到的'+rank+name+'还不足以改计划，继续等'+name+original+'。'};
    const title=seen+'，'+backup;
    // The native heading rejects long captions as a whole. Keep both names
    // in the compact version and the full condition in its expanded detail.
    const compact=[...title].length>18?'对手'+rank+name+'，'+(q.ready?'先靠':'先补')+alt:undefined;
    return {title,compact,detail:'刚看的对手有'+rank+name+'。'+backup+'，'+conditional+'。'};
  }

  // An unobserved proposal is free. Either the rendered desktop panel or the
  // native HUD can acknowledge it, once. Acknowledged cards are not re-asked.
  function tracker(){
    let current=null,next=0,muted=false,looked=false,star=0,last=0,seenAt=0,until=0;
    const shown=[];
    function clear(){current=null;looked=false;star=0;seenAt=until=0;}
    function reset(){clear();muted=false;last=0;shown.length=0;}
    function update(q,now=Date.now()){
      const turn=T.turn(q?.round);
      if(!turn||turn<last||muted||expired(now)){clear();return null;}
      last=turn;
      if(current?.key===q.key){
        if(looked&&!current.returned){
          const fresh=seenAt>0&&now>=seenAt&&now-seenAt<=5000;
          current={...q,token:++next,returned:true,star:fresh?star:0};
          until=now+5000;
        }
        return current;
      }
      if(looked){clear();return null;}
      clear();
      if(shown.length>=2||shown.some(x=>x.id===q.id||turn-x.turn<3))return null;
      current={...q,token:++next};
      return current;
    }
    function visible(token){
      if(!current||token!==current.token||current.returned||shown.at(-1)?.token===token)return false;
      shown.push({turn:last,id:current.id,token});
      return true;
    }
    function dismiss(token,mute=false){
      if(!current||token!==current.token)return false;
      visible(token);
      if(mute)muted=true;
      clear();
      return true;
    }
    function observe(seen){
      if(!current||current.returned||shown.at(-1)?.token!==current.token){clear();return;}
      looked=true;
      // The next view may belong to another player. Never report a previous
      // sighting as evidence from the last board the player switched to.
      star=seenAt=0;
      if(seen?.observed!==current.round)return;
      const found=seen.stars.find(p=>p.id===current.id);
      if([1,2,3].includes(found?.star)){
        star=found.star;seenAt=seen.atMs;
      }
    }
    function expired(now=Date.now()){return until>0&&now>=until;}
    function active(token,now=Date.now()){return !!current&&token===current.token&&!muted&&!expired(now);}
    function mute(){clear();muted=true;}
    return {update,clear,reset,visible,dismiss,observe,mute,expired,active,get muted(){return muted;},get returning(){return looked;}};
  }
  const api={proposed,text,tracker};
  if(typeof module==='object')module.exports=api;else root.ScoutTurn=api;
})(globalThis);
