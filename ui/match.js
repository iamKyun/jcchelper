'use strict';
// Only the live, current recommendation owns this panel. Browsing another guide never changes it.
const Match=(()=>{
  // A hidden tab, a clipped card or the panel behind a modal is not a view.
  let scoutView;
  function acknowledgeScout(){
    if(document.visibilityState!=='visible'||!document.hasFocus()||tab!=='live'||dialog.open||Settings.visible()||Coach.refreshing())return;
    const title=$('#matchPanel [data-scout]');
    if(!title)return;
    const rect=title.getBoundingClientRect();
    if(rect.height>0&&title.contains(document.elementFromPoint(rect.left+rect.width/2,rect.top+rect.height/2)))
      Coach.scoutVisible(+title.dataset.scout);
  }
  function scoutNote(q){
    if(!q)return '';
    const respond=(action,glyph,caption)=>Actions.button('class="text" data-coach="'+action+
      '" data-id="'+q.token+'"',glyph,caption,null,caption);
    return '<section class="matchPivot" aria-label="本局侦察"><div><b data-scout="'+q.token+'">'+
      esc(q.title)+'</b><p>'+esc(q.detail)+'</p></div><div class="teamReplies">'+
      respond('muteScout','moon','本局不再提醒')+
      respond('dismissScout','check',q.returned?'知道了':'这次跳过')+'</div></section>';
  }
  function directions(plan){
    const {b,rows}=plan;
    if(b.lock||rows.length<2)return '';
    return '<div class="matchDirections" aria-label="选择本局阵容">'+rows.slice(0,3).map(({c,matched,required,direction,exclusive})=>{
      const units=E.playable(c),carry=units.find(h=>h.isCarry)||units[0];
      const count='已有 '+matched.length+' / '+units.length;
      const note=required.length?'需指定强化':exclusive?'已选专属强化':direction||count;
      const detail=[c.name,note,note!==count&&count].filter(Boolean).join(' · ');
      return '<div class="matchOption" title="'+esc(detail)+'"><button data-do="playComp" data-id="'+esc(c.compId)+'" aria-label="'+esc('本局使用 · '+detail)+'">'+
        image('h',carry.heroId)+'</button><div><b>'+esc(c.name)+'</b><small>'+esc(note)+'</small></div></div>';
    }).join('')+'</div>';
  }
  function hexes({b,picks,play}){
    const lead=picks[0];
    return '<div class="matchHex">'+[0,1,2].map(i=>{
      const pick=picks.find(p=>p.i===i),best=pick&&pick===lead&&pick.score>0;
      const button=pick?Actions.button('data-coach="take" data-id="'+esc(pick.id)+'" class="text"','check',
        (b.augments.includes(pick.id)?'已选 · ':'记为已选 · ')+pick.name):'';
      return '<section class="'+(best?'preferred':'')+'"><div><small>第 '+(i+1)+' 项'+(best?' · 优先':play.refresh===i?' · 可考虑刷新':'')+'</small>'+button+'</div>'+
        '<b>'+esc(pick?.name||'未读到')+'</b><span>'+esc(pick?.why||'')+'</span></section>';
    }).join('')+'</div>';
  }
  function teamChoice(choice){
    if(!choice)return '';
    const pivot=choice.kind==='switch';
    const control=(key,glyph,caption,cls)=>Actions.button('class="'+cls+'" data-do="'+key+
      '" data-id="'+esc(choice.id)+'" data-token="'+choice.token+'"',glyph,caption+' · '+choice.name,null,caption);
    return '<section class="matchPivot" aria-label="本局选阵建议">'+
      '<div><b>'+(pivot?'考虑转 ':'建议锁定 ')+esc(choice.name)+'</b><span>'+esc(choice.reason)+'</span>'+
      '<p>'+esc(choice.detail)+'</p></div><div class="teamReplies">'+
      control('keepTeam',pivot?'shield':'refresh',pivot?'保持原阵':'继续自动','text')+
      control(pivot?'switchComp':'confirmTeam',pivot?'swap':'lock',pivot?'改用这套':'本局锁定','primary')+'</div></section>';
  }
  function moves({b,r,choice,route,recruits,play,quest}){
    const waiting=b.rolling||b.combat,offer=!waiting&&r.offer;
    const changing=quest?.path?.length&&play.transfer;
    if(quest?.dynamic&&(!offer||offer.targets.every(h=>h.heroId===quest.completion))||changing&&!offer)
      return '<div class="matchBusy">正在读商店</div>';
    const cards=offer?offer.targets:play.transition.find.map(id=>recruits.find(h=>h.heroId===id));
    const row=cards.map(h=>{
      const cost=offer&&E.shopCost(b.economy.gold,h.price,b.funds);
      const merge=(!offer||cost)&&E.mergeLabel(h);
      const badge=merge?(h.merge||'合')+icon('star'):esc(h.role);
      const desc=cost?' · 买后 '+cost.left+' 金'+(cost.loss?'，少 '+cost.loss+' 金利息':''):'';
      return '<div class="matchUnit" data-unit="'+esc(h.heroId)+'">'+
        heroButton(h.heroId,image('h',h.heroId),'heroHit',h.heroName+' · '+(merge||h.role)+desc)+
        '<div><b>'+esc(short(h.heroName))+'</b><small>'+badge+icon('coins')+esc(h.price??'–')+
        (cost?' → '+cost.left+(cost.loss?'<em>'+icon('chart')+'−'+cost.loss+'</em>':''):'')+'</small></div></div>';
    }).join('');
    const next=quest&&!play.tempo.bank?quest.step:play.tempo.action;
    const pace=!quest||quest.remix&&!quest.transfer;
    const {upgrade:up,roll,saving}=play.tempo;
    const operating=(roll?.max||roll?.stopped)&&pace?Timeline.rollRow(play.tempo).outerHTML:
      '<strong>'+esc(next)+'</strong>'+(saving&&pace?'<small>'+icon('coins')+'差 '+(saving-b.economy.gold)+'</small>':up&&pace?'<small>'+icon('coins')+up.threshold+
        (up.gap?' · '+(up.afterBuy?'买后':'')+'差 '+up.gap:' · 可升')+'</small>':'');
    const budget=route.floor==null?'':icon('shield')+(saving?route.floor:up?.floor??route.floor);
    const pivot=waiting?'':teamChoice(choice);
    return '<div class="matchBusy">正在读商店</div><div class="matchMove matchShop"><b>'+(offer?'商店':'留意')+'</b><div class="matchUnits">'+(row||'等待下一轮来牌')+'</div></div>'+
      (offer&&!offer.budget?'<div class="matchCost">'+esc(offer.detail)+'</div>':'')+
      (changing||quest?.dynamic?'':'<div class="matchMove"><b>'+(waiting?'下轮':'运营')+'</b>'+operating+((roll?.max||roll?.stopped)&&pace?'':'<small title="计划保留金币">'+budget+'</small>')+'</div>')+pivot;
  }
  const name=id=>esc(short(heroes[id]?.name||''));
  const portrait=id=>heroButton(id,image('h',id));
  const item=id=>'<img src="'+baseImage+db.set+'-i'+esc(id)+'.png?v='+artRev+'" title="'+esc(items[id]?.name)+'" alt="'+esc(items[id]?.name)+'">';
  function rowTitle(glyph,title,meta=''){
    return '<div class="playTitle">'+icon(glyph)+'<b>'+title+'</b><small>'+esc(meta)+'</small></div>';
  }
  function loadout(play,draft){
    const {draft:wants}=play.gear;
    const parts=wants.map(g=>{
      const note=(g.now?'可合 ':'目标 ')+esc(items[g.equipId]?.name),owner=name(g.heroId);
      return '<div class="needItem" title="'+note+' · '+owner+'">'+item(g.id)+
        '<div><b>'+esc(items[g.id]?.name)+'</b><small>'+note+'</small>'+(draft?'<small>'+owner+'</small>':'')+'</div></div>';
    }).join('');
    if(draft)return '<section class="draftView">'+rowTitle('gear','选秀优先级','按阵容缺件推算')+
      '<div class="draftParts">'+(parts||'暂无明确缺件')+'</div></section>';
    return parts?'<section class="playBlock">'+rowTitle('gear','选秀留意','优先级从左到右')+
      '<div class="draftParts">'+parts+'</div></section>':'';
  }
  function tracking({play,b}){
    const {tracks,danger}=play.money;
    if(!tracks.length)return '';
    const cards=tracks.map(t=>{
      const hint=t.locked?'待解锁':t.unknown?'已见 '+t.have+' 张':'差 '+t.need+' 张';
      return '<div class="chaseUnit">'+portrait(t.id)+'<div><b>'+name(t.id)+'</b><small>'+hint+'</small>'+
        '<div class="pips">'+Array.from({length:t.goal},(_,k)=>'<i class="'+(k<t.have?'on':'')+'"></i>').join('')+'</div></div></div>';
    }).join('');
    const first=tracks.find(t=>!t.locked),calc=first?.calc;
    const n=first?.rolls,percent=x=>x==null?'–':esc(x)+'%';
    const detail=calc?'<details data-play="odds"><summary><span>'+name(first.id)+' · 单刷约 '+percent(calc.one)+'</span><span>'+
      (n>0?n+' 刷见牌约 '+percent(calc.hit):'查看估算')+'</span></summary><div>'+
      '<span>升一级后单刷 '+percent(calc.next)+'</span><span>已侦察占用约 '+calc.others+' 张</span>'+
      (n==null?'':'<span>本轮刷新预算 '+(n*2)+' 金</span>')+
      (calc.finish==null?'':'<span title="2,048 次模拟，扣除买牌费用，按本轮停手线估算">预算内搜齐约 '+percent(calc.finish)+'</span>')+
      (calc.cost!=null&&!first.unknown?'<span>原地搜齐均值约 '+calc.cost+' 金</span>':'')+
      '<small>参考'+esc(calc.source)+'，按已知卡池估算。每次按 5 格计，不计免费刷新和特殊机制。见牌率只算至少出现一次。搜齐率按 2,048 次模拟估算，扣除买牌费用，按本轮预算估算。</small></div></details>':'';
    return '<section class="playBlock">'+rowTitle('star','追牌进度',danger?'按近期掉血约 '+danger+' 败出局':b.economy.level?b.economy.level+' 级':'')+
      '<div class="chaseLine">'+cards+'</div>'+detail+'</section>';
  }
  function deployment({play,b,quest}){
    const marker=Coach.currentMark();
    const placement=marker?.kind==='position'?marker:null;
    const {positions:local,note}=play.layout;
    // The full grid must agree with the live pointer. Never change the
    // stored layout, or the next validation would use the model's own move.
    const positions=placement?[...local.filter(p=>p.id!==placement.id),placement]:local;
    const bench=Array.from({length:9},(_,n)=>{
      const p=play.move.bench.find(x=>x.slot===n);
      const marked=marker?.kind==='deploy'&&p?.id===marker.id&&play.transfer?.slot===n;
      const flag=marked&&quest?.ready&&quest.tenth!==p.id?'换回':p?.flag;
      return '<div class="benchCell '+(marked?'aiBench':flag?'flagged':'')+'">'+(p?.id?portrait(p.id):p?'?':'')+(flag?'<small>'+esc(flag)+'</small>':'')+'</div>';
    }).join('');
    const rivals=b.rivals.filter(x=>x&&E.rivalAge(b.round,x)<7);
    const marked=positions.length||play.move.bench.some(p=>p.id);
    if(!marked&&!rivals.length)return '';
    const grid=positions.length?'<div class="liveGrid">'+Array.from({length:4},(_,y)=>'<div>'+Array.from({length:7},(_,x)=>{
      const u=positions.find(p=>p.row===y+1&&p.col===x+1);
      const selected=placement&&u===placement;
      return '<div class="'+(selected?'aiCell':u?.carry?'carry':'')+'">'+(u?portrait(u.id):'')+'</div>';
    }).join('')+'</div>').join('')+'</div>':'';
    const rivalsView=rivals.length?'<div class="seenRivals">'+rivals.map(t=>'<span>'+esc(db.comps.find(c=>c.compId===t.id)?.name||'未知')+
      (t.side===1?' · 右':t.side===-1?' · 左':'')+(t.inferred?' · 推测':'')+'</span>').join('')+'</div>':'';
    return '<section class="playBlock deployment">'+rowTitle('board','站位与备战席',rivals.length?'已记录 '+rivals.length+' 家':'')+
      (grid?'<small>'+esc(placement?'AI 建议 · '+placement.row+' 排 '+placement.col+' 列':note)+'</small>'+grid:'')+(play.move.bench.length?'<div class="benchLine">'+bench+'</div>':'')+rivalsView+'</section>';
  }
  function optionRow(row,s,b){
    const {adds,remove,missing}=row;
    const incoming=[...missing,...adds].map(id=>{
      const held=adds.includes(id),seen=b.shop.includes(id);
      const label=held?'备战席 '+(s.slots[id]+1)+' · '+s.stars[id]+' 星':
        (seen?'本店':'待找')+' · '+heroes[id].price+' 金';
      return '<span class="traitPick '+(held?'inHand':seen?'inShop':'')+'">'+portrait(id)+
        '<span><b>'+name(id)+'</b><small>'+label+'</small></span></span>';
    }).join('');
    const extra=s.nine&&row.value>s.target?'<small>多开 '+(row.value-s.target)+' 个 · </small>':'';
    const progress=s.goal?'<strong class="traitScore">'+extra+'<small>预计</small> '+Math.min(row.value,s.target)+' / '+s.target+(s.nine?'':' '+s.unit)+'</strong>':'';
    const gold=b.economy.gold;
    const budget=E.shopCost(gold,row.cost,b.funds);
    const cost=!missing.length?'无需买牌':!row.fits?'备战席空间不足':!row.shelf?(missing.length>1?'牌价共 '+row.cost+' 金':'等来牌'):
      b.funds?.checking?'先核对投资图标':!Number.isInteger(gold)?'金币待核对':!budget?(b.funds?.protect?'保留 '+b.funds.protect+' 金，':'')+'还差 '+(row.cost+(b.funds?.protect||0)-gold)+' 金':'买后余 '+budget.left+' 金'+(budget.loss?'，少 '+budget.loss+' 金利息':'');
    const note=[remove.length?'试换下 '+remove.map(name).join('、'):'补空位',cost].filter(Boolean).join(' · ');
    const diff=row.breakpoints.map(t=>{
      const description=t.name+' · '+t.at+' 档'+(t.partners.length?' · 试算在场 '+t.partners.map(id=>heroes[id].name).join('、'):'');
      const tag=t.better?'b':'em';
      return '<'+tag+' tabindex="0" data-tip="'+esc(description)+'" aria-label="'+esc(description)+'">'+
        (t.better?'＋ ':'− ')+esc(t.name)+' '+t.was+' → '+t.now+'</'+tag+'>';
    }).join('');
    return '<div class="traitOption"><div class="traitPicks">'+incoming+progress+'</div>'+
      '<div class="traitDelta">'+diff+'<small>'+note+'</small></div></div>';
  }
  function trackGoal(id,active=false){
    const label=heroes[id].name;
    const title=active?'取消追踪'+label+'，恢复按阵容推算':'本局追踪'+label+'的进度和补法，保留锁定阵容';
    return '<span class="traitToggle">'+(active?'已追踪':'')+
      Actions.button('class="text" data-coach="trackTrait" data-id="'+esc(id)+'" aria-pressed="'+active+'"','calibrate',title)+'</span>';
  }
  function otherGoals(plans,nearby=false,canTrack=false){
    if(!plans?.length)return '';
    return '<div class="traitGoals"><b>'+(nearby?'手牌顺带可达标 · 仅供参考':'其他解锁目标')+'</b>'+plans.map(p=>{
      const progress=p.panel!=null?'任务栏 '+p.panel:(p.partial?'至少 ':'估计 ')+p.current;
      const slot=nearby&&p.best?p.slots[p.best.adds[0]]:null;
      const alt=slot==null?'':'备战席 '+(slot+1)+' · '+heroes[p.best.adds[0]].name+'，'+
        (p.best.remove.length?'试换下'+heroes[p.best.remove[0]].name:'补空位')+'，预计 '+p.target+'/'+p.target+'，等结算确认';
      const note=alt||p.hint||(!p.safe?'等位置和星级确认':p.needLevel?'到 '+p.needLevel+' 级再核对':'还需其他来牌');
      return '<div class="traitPick" data-trait-goal="'+p.goal+'">'+portrait(p.goal)+'<span><b>'+name(p.goal)+
        '</b> · '+progress+'/'+p.target+(p.nine?'':' '+p.unit)+'<small>'+esc(note)+'</small></span>'+
        (canTrack&&!p.nine?trackGoal(p.goal):'')+'</div>';
    }).join('')+'</div>';
  }
  function lookupRow({name:trait,opening,was,next,picks},s,b){
    const meta=traitMap[trait];
    const choices=picks.map(({id,source,remove,delta,cost,fit})=>{
      const watched=Coach.watching(id),label=heroes[id].name;
      const sourceName=source===0?'备战席 '+(s.slots[id]+1):source===3?'待找':'本店';
      const balance=source!==2?'':s.full?' · 已满':b.funds?.checking?' · 核对投资图标':Number.isInteger(b.economy.gold)?' · 差 '+(cost+(b.funds?.protect||0)-b.economy.gold)+' 金':' · 核对金币';
      const info=sourceName+(cost?' · '+cost+' 金':' · '+s.stars[id]+' 星')+balance;
      const trade=remove?'试换下'+heroes[remove].name:'补空位';
      const note=label+' · '+info+(fit?' · 阵容需要':'')+' · '+trade+'，'+delta;
      return '<div class="traitPick lookupPick '+(source===0?'inHand':source<3?'inShop':'')+'">'+
        heroButton(id,image('h',id),'heroHit',note)+'<span><b>'+esc(label)+'</b><small>'+esc(info)+'</small>'+
        (remove?'<small>'+esc(trade)+'</small>':'')+'</span>'+
        Actions.button('class="text'+(watched?' watching':'')+'" data-do="watch" data-id="'+esc(id)+'" aria-pressed="'+watched+'"',
          'star',(watched?'取消本局关注 · ':'本局关注来牌 · ')+label)+'</div>';
    }).join('');
    return '<div class="traitRow" data-lookup="'+esc(trait)+'"><div>'+
      (meta?.id?image('t',meta.id,'traitIcon'):'')+'<b>'+esc(trait)+'</b><small>'+(opening?'新开':'升档')+
      ' · '+was+' / '+next+'</small></div><div class="lookupPicks">'+choices+'</div></div>';
  }
  function bindLookup(container,plan){
    const detail=container.querySelector('[data-play="findTraits"]');
    if(!detail)return;
    const fill=()=>{
      if(!detail.isConnected||!detail.open||Coach.refreshing())return;
      const {rows,nearby}=Coach.traitChoices();
      const html=otherGoals(nearby,true,!plan.quest&&Coach.inGame())+(rows.length?'<p>每次只试一张。点星标关注来牌，悬停头像查看换下后会失去什么。升档不增加史密奇的羁绊数。</p>'+
        rows.map(t=>lookupRow(t,plan.synergy,plan.b)).join(''):'<p>目前没有能保住羁绊总数的单张补法，先留主力。</p>');
      if(detail._list===html)return;
      const focus=document.activeElement,group=focus.closest('.traitRow')?.dataset.lookup;
      detail._list=html;
      detail.querySelector('.lookupList').innerHTML=html;
      if(group&&focus.dataset.id){
        const row=[...detail.querySelectorAll('.traitRow')].find(x=>x.dataset.lookup===group);
        const hit=[...row?.querySelectorAll('button')||[]].find(x=>x.dataset.id===focus.dataset.id&&x.dataset.do===focus.dataset.do);
        (hit||detail.querySelector('summary')).focus({preventScroll:true});
      }
    };
    detail.ontoggle=fill;
    fill();
  }
  function synergy({synergy:s,quest,b,r,play}){
    if(!s||state.held||b.combat||b.rolling)return '';
    const selected=b.traitFocus==='7552';
    const auto=!!quest?.ids||E.playable(r.c).some(h=>h.heroId==='7552');
    const tracked=!quest&&!selected&&b.traitFocus===s.goal&&s.goal;
    const switcher=tracked?trackGoal(tracked,true):b.tasks['7552']?.special&&!b.tasks['7552'].ready&&(!auto||selected)?
      '<span class="traitToggle">'+(selected?'已跟踪':'史密奇')+
      Actions.button('class="text" data-coach="trackSmeech" aria-pressed="'+selected+'"','calibrate',
        selected?'取消本局史密奇跟踪，恢复按阵容推算':'本局优先凑史密奇的九个羁绊，保留当前阵容')+'</span>':'';
    const solving=quest?.dynamic;
    const best=s.best;
    const label=solving?(quest.transfer?'手牌可达标':best?.complete?'还缺 '+best.missing.length+' 张':'羁绊明细'):
      s.goal?name(s.goal)+' · '+(s.nine?'非单人羁绊':s.groups.map(esc).join('或')):'羁绊试算';
    const now=s.goal?(s.partial?'至少 ':'')+s.current+' / '+s.target+(s.nine?'':' '+s.unit):s.traits.length+' 个';
    const caption=solving&&s.current===quest.value?
      (quest.transfer?'换入 '+quest.path.length+' 人 · 0 金':best?.missing.length?'手牌最多 '+s.heldMax+'/'+s.target:
        best&&!best.complete?'仍差 '+(s.target-best.value)+' 个':''):
      s.panel!=null?'任务栏 '+s.panel+'/'+s.target+(s.panel!==s.current?' · 估计 '+now:''):'弈子估计 '+now;
    const heading='<div class="traitHead">'+icon('layers')+'<b>'+label+'</b><small>'+caption+'</small>'+switcher+'</div>';
    const traits=s.traits.map(t=>{
      const meta=traitMap[t];
      return '<span data-tip="'+esc(t+' · '+meta?.numList?.replaceAll('|',' / '))+'">'+
        (meta?.id?image('t',meta.id,'traitIcon'):'')+esc(t)+'</span>';
    }).join('');
    const separate=!!(best&&(solving&&quest.transfer||!s.goal&&play.transfer));
    const first=best&&!separate?optionRow(best,s,b):'';
    const rest=s.options.slice(1);
    const note=!s.safe?'位置或星级待核对，先不安排换人':s.conflict?'估算与任务栏不符，先别拆阵':
      s.needLevel?'到 '+s.needLevel+' 级再核对，先别拆阵':s.hold?'先核对任务栏，等结算确认':
      best&&s.goal&&!best.complete?'这组还差 '+(s.target-best.value)+' '+s.unit+'，先留牌':'';
    const why=separate?'查看'+(solving?'换人前后':'其他补法')+'与羁绊明细':rest.length?'另有 '+rest.length+' 种补法':'查看羁绊明细';
    const hand=s.hand?'<p>只用手牌最多到 '+s.heldMax+'/'+s.target+'，还不能达标，先别拆阵。</p>'+optionRow(s.hand,s,b):'';
    const detail='<details data-play="traits"><summary><span>'+why+'</span><small>场上估计已开 '+s.traits.length+' 个</small>'+icon('arrowDown')+'</summary>'+
      '<div class="traitList">'+(traits||'<small>暂未核对到生效羁绊</small>')+'</div>'+
      (separate?s.options:rest).map(row=>optionRow(row,s,b)).join('')+hand+otherGoals(s.others,false,!quest&&!auto&&Coach.inGame())+
      '<p>相同弈子只算一次。'+(s.nine?'单人专属和需额外条件的合奏不计入估算。':'')+
      '商店与待找的牌按一星试算，买到后再核对。转职和特殊效果以游戏为准。</p></details>';
    const lookup=s.safe&&!s.hold&&!s.conflict&&!quest?.met?
      '<details data-play="findTraits"><summary><span>按羁绊找牌</span><small>一张能新开或升档</small>'+icon('arrowDown')+'</summary><div class="lookupList"></div></details>':'';
    return '<section class="traitPlan">'+heading+first+(note&&!solving?'<p>'+esc(note)+'</p>':'')+detail+lookup+'</section>';
  }
  function decision({play,b,swap,quest}){
    if(quest&&!b.rolling){
      const group=quest.display||quest.ids;
      const cards=!group.length||quest.ready&&!quest.remix?'':'<div class="questUnits" style="--slots:'+group.length+'">'+group.map(id=>{
        const state=quest.field.includes(id)?'在场':quest.bench.includes(id)?'备战席':b.units.includes(id)?'持有':b.shop.includes(id)?'商店':'缺少';
        return '<span data-state="'+state+'" title="'+esc(heroes[id].name)+' · '+state+'">'+portrait(id)+'<small>'+state+'</small></span>';
      }).join('')+'</div>';
      const path=quest.path||[],goal=b.tasks['7552']?.target;
      const moves=path.slice(0,3).map((m,i)=>'<span class="questPair"><small>'+(i?'复核后':'现在')+'</small>'+
        (m.remove?portrait(m.remove)+icon('arrow'):icon('plus'))+portrait(m.add)+
        (!quest.ready&&!quest.early&&goal?'<small title="换入后预计开启的非单人羁绊">'+Math.min(goal,m.count)+'/'+goal+'</small>':'')+'</span>').join('');
      const hint=path.length?(quest.dynamic?'备战席 '+(path[0].slot+1)+' · '+path[0].step+' · ':'')+
        (path[0].delta||'换下先留，换后再核对'):quest.dynamic&&quest.projection?'':quest.detail;
      const heading=quest.early?quest.phase:('史密奇 · '+quest.phase);
      const meter=quest.dynamic&&goal&&quest.value!=null?'<div class="questMeter" aria-hidden="true">'+
        Array.from({length:goal},(_,i)=>'<i class="'+(i<quest.value?'lit':i<quest.projection?.best?.value?'possible':'')+'"></i>').join('')+'</div>':'';
      return '<section class="quest95">'+rowTitle('flag',heading,quest.ready?'成型阶段':quest.early?'过渡':quest.count)+meter+cards+
        (moves?'<div class="questSteps">'+moves+(path.length>3?'<small>共 '+path.length+' 步</small>':'')+'</div>':'')+
        (hint?'<p>'+esc(hint)+'</p>':'')+'</section>';
    }
    if(b.combat||b.rolling||b.draft||b.choices.some(Boolean)||swap)return '';
    const note=play.sell||play.mission||play.preference;
    if(!note)return '';
    return '<div class="matchNow">'+icon(play.mission===note?'flag':'spark')+'<b>'+esc(note)+'</b></div>';
  }
  function paint(plan){
    const container=$('#matchPanel');
    if(!container)return;
    const {b,r}=plan,choosing=b.choices.some(Boolean);
    const phase=state.held?'上次读盘':b.draft?'选秀':choosing?'强化选择':b.combat?'战斗中':b.rolling?'商店刷新':'备战';
    const sea=plan.quest?.remix;
    const owned=r.matched.length+Number(!!sea&&b.units.includes('7552')),total=E.playable(r.c).length+Number(!!sea);
    const wait=plan.awaitingHex;
    const tactics=!wait&&Timeline.tactics(plan.quest?.path?.length?{...plan.play,transfer:null}:plan.play);
    const progress=!b.lock&&(choosing||b.draft)?'':'<div class="matchCount"><strong>'+(plan.quest?'成型 ':'已持有 ')+owned+' / '+total+'</strong>'+
      '<progress aria-label="目标阵容持有进度" max="'+total+'" value="'+owned+'"></progress></div>';
    const html='<div class="matchHeader"><small>'+esc([b.round,phase].filter(Boolean).join(' · '))+'</small>'+
      progress+'</div>'+
      (plan.play.preference?'<details class="matchMemory"><summary>'+icon('book')+'教练记忆</summary><p>'+esc(plan.play.preference)+'</p></details>':'')+
      (wait?'<section class="matchPivot"><div><b>'+esc(wait.title)+'</b><p>'+esc(wait.detail)+'</p></div>'+
        Coach.confirmRequired(wait)+'</section>':
        choosing?hexes(plan):b.draft?loadout(plan.play,true):decision(plan)+scoutNote(plan.scout)+(tactics.childElementCount?tactics.outerHTML:'')+moves(plan)+synergy(plan)+directions(plan)+
        '<div class="matchTools">'+(plan.quest?.dynamic||sea&&(!plan.quest.ready||plan.play.transfer)?'':tracking(plan))+loadout(plan.play,false)+deployment(plan)+'</div>');
    container.classList.toggle('refreshing',Coach.refreshing());
    const markShown=()=>{
      if(plan.choice&&!Coach.refreshing()&&container.querySelector('.teamReplies'))Coach.choiceVisible(plan.choice.token);
      if(plan.scout)requestAnimationFrame(acknowledgeScout);
    };
    if(container._view===html){markShown();bindLookup(container,plan);return;}
    const open=new Set([...container.querySelectorAll('details[data-play][open]')].map(el=>el.dataset.play));
    const focus=container.contains(document.activeElement)?document.activeElement:null;
    container._view=html;
    container.innerHTML=html;
    scoutView?.disconnect();
    const scoutTitle=container.querySelector('[data-scout]');
    if(scoutTitle){
      if(!scoutView){
        scoutView=new IntersectionObserver(acknowledgeScout,{threshold:.8});
        document.addEventListener('visibilitychange',acknowledgeScout);
        window.addEventListener('focus',acknowledgeScout);
      }
      scoutView.observe(scoutTitle);
    }
    for(const el of container.querySelectorAll('details[data-play]')){
      if(open.has(el.dataset.play))el.open=true;
      if(focus?.parentElement?.dataset.play===el.dataset.play)el.querySelector('summary')?.focus({preventScroll:true});
    }
    bindLookup(container,plan);
    markShown();
    if(plan.choice&&focus?.dataset.token===String(plan.choice.token)&&focus.closest('.teamReplies'))
      container.querySelector('.teamReplies [data-do="'+focus.dataset.do+'"]')?.focus({preventScroll:true});
    if(plan.scout&&focus?.dataset.id===String(plan.scout.token)&&focus.closest('.teamReplies'))
      container.querySelector('.teamReplies [data-coach="'+focus.dataset.coach+'"]')?.focus({preventScroll:true});
    if(focus?.dataset.coach==='trackSmeech')container.querySelector('[data-coach=trackSmeech]')?.focus({preventScroll:true});
    if(focus?.dataset.coach==='trackTrait'){
      const match=[...container.querySelectorAll('[data-coach=trackTrait]')].find(el=>el.dataset.id===focus.dataset.id);
      (match||container.querySelector('[data-play=traits] summary'))?.focus({preventScroll:true});
    }
  }
  return {paint};
})();
