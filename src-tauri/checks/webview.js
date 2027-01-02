(async()=>{
  const pause=ms=>new Promise(resolve=>setTimeout(resolve,ms));
  const check={};
  const submit=fields=>window.__TAURI__.core.invoke('dispatch',{msg:{type:'smoke',...fields}});
  async function snap(step){
    await pause(330);
    // A restored WebView can take a moment to resume producing WGC frames.
    for(let attempt=0;attempt<3;attempt++){
      const captured=new Promise((ok,fail)=>{
        window.__buddySnapshot=ok;
        setTimeout(()=>fail(new Error('Timeout '+step)),6000);
      });
      await submit({step});
      check[step]=await captured;
      if(!check[step].error)return;
      if(attempt<2)await pause(350*(attempt+1));
    }
    throw Error(step+' · '+check[step].error);
  }
  try{
    await pause(700);
    const q=s=>document.querySelector(s), all=s=>Array.from(document.querySelectorAll(s));
    const name=el=>el.getAttribute('aria-label');
    const audit=()=>{
      for(const b of all('button')){
        // A selectedcontent button is the browser's inert value display.
        if(b.matches('select>button:first-child:has(>selectedcontent)')){
          const selected=b.parentElement.selectedOptions[0];
          if(b.type!=='button'||b.textContent!==(selected?.textContent||''))throw Error('Incorrect picker label '+b.parentElement.id);
          continue;
        }
        const glyph=b.querySelector('svg,img,canvas');
        const invalidText=b.id==='aboutShortcut'?!b.querySelector('#appVersion')?.textContent:
          b.matches('.settingsSide button[data-pane]')?b.textContent.trim()!==name(b):
          b.hasAttribute('data-caption')?b.querySelector('.actionLabel')?.textContent!==(b.dataset.caption||name(b)):
          /[a-zA-Z\u4e00-\u9fff]/.test(b.textContent);
        const badge=b.matches('.boardPiece>.pieceChange,.hero>.pickChange');
        const plainAdd=b.dataset.glyph==='plus'&&(!badge||b.hasAttribute('data-caption'));
        if(!name(b)||!glyph||glyph.querySelector('path[d="undefined"]')||invalidText||plainAdd)
          throw Error('unexpected button label or glyph '+b.outerHTML.slice(0,115));
      }
      check.buttonChecks=(check.buttonChecks||0)+1;
    };
    const hover=async b=>{
      // Restoring a page can dispatch a late scroll/blur and dismiss an
      // earlier hover. Wait for layout, then check the actual tooltip.
      await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
      const t=q('#buttonTip');
      for(let attempt=0;attempt<2;attempt++){
        b.dispatchEvent(new PointerEvent('pointerover',{bubbles:true}));
        for(let i=0;i<10;i++){
          await pause(45);
          if(t.hidden||t.textContent!==(b.dataset.tip||name(b)))continue;
          const box=t.getBoundingClientRect();
          return box.top>=0&&box.left>=0&&box.right<=innerWidth&&box.bottom<=innerHeight;
        }
        leave(b);
      }
      return false;
    };
    const leave=b=>b.dispatchEvent(new PointerEvent('pointerout',{bubbles:true}));
    const hasCaption=(selector,caption)=>{
      const b=q(selector),label=b?.querySelector('.actionLabel');
      return !!label?.clientWidth&&label.textContent===caption&&b.scrollWidth<=b.clientWidth+1;
    };
    const filterLibrary=value=>{
      const filter=q('#libraryFilter');
      filter.value=value;filter.dispatchEvent(new Event('change'));
    };
    const libraryTools=(settled=false)=>{
      // An arriving tab translates the whole workspace by 12 px. Test the
      // controls against that surface, then the settled surface against the window.
      const surface=q('#content').getBoundingClientRect();
      if(settled&&(surface.left < -1||surface.right>innerWidth+1))return false;
      const fits=selector=>{
        const node=q(selector),box=node.getBoundingClientRect();
        return box.width>0&&box.left>=surface.left-1&&box.right<=surface.right+1&&node.scrollWidth<=node.clientWidth+1;
      };
      return ['#heading','#libraryQuery','#filters','#searchBox','#libraryFilter','#sort','#libraryCount'].every(fits)&&
        hasCaption('#openPoster','一图流导入')&&hasCaption('#openStudio','AI 构筑')&&hasCaption('#newRoster','新建阵容')&&
        q('#libraryCount').textContent===all('#list .card').length+' 套'&&!q('#shelfTitle').clientWidth&&!q('#mainActions').clientWidth;
    };
    const tabFits=id=>{
      const main=q('main'),rail=q('#coachRail'),content=q('#content');
      return q('nav [aria-current=page]')?.dataset.id===id&&
        (id==='live'?rail.clientWidth>0&&content.clientWidth>0&&rail.clientWidth+content.clientWidth<=main.clientWidth+1:
          !rail.getClientRects().length&&Math.abs(content.clientWidth-main.clientWidth)<=1)&&
        q('#review').hidden===(id!=='review');
    };
    check.tabLabels=all('header nav button').map(b=>b.textContent.trim());
    const navArt=all('header nav button .glyphArt');
    const duel=navArt[0];
    check.iconArt=navArt.map(svg=>svg.dataset.art).join(',')==='swords,library,chart'&&
      duel.querySelectorAll('image.blade[href="icons/sword.png"]').length===2&&
      !!duel.querySelector('.impact[href="icons/spark.png"]')&&!!navArt[1].querySelector('.leaf')&&
      navArt[2].querySelectorAll('.bar').length===3&&
      all('.glyphArt image').every(img=>/^icons\/[a-zA-Z]+\.png$/.test(img.getAttribute('href')));
    await Promise.all([...new Set(all('.glyphArt image').map(img=>img.getAttribute('href')))].map(async file=>{
      const image=new Image();image.src=file;await image.decode();
      check.iconArt&&=image.naturalWidth===96&&image.naturalHeight===96;
    }));
    check.noHints=!q('#shortcut')&&!q('kbd')&&!/Ctrl\s*\+|快捷键/i.test(document.body.innerHTML);
    check.coachHomeLayout=!q('aside,#importShot,#autoRead,[data-do=picture],[data-do=once],button[data-do=paste]')&&
      ['#start','#scanTarget','#importCode','.assistantBtn','#board','#boardToggle','#railLog'].every(sel=>!!q('#coachRail '+sel))&&
      q('#coachRail').getBoundingClientRect().right<=q('#content').getBoundingClientRect().left+1&&q('#boardDrawer').hidden;
    const fromClipboard=async()=>{
      pasteBoard();
      for(let i=0;i<70&&importing;i++)await pause(60);
      if(importing)throw Error('Clipboard import stuck');
      return q('#toast').textContent;
    };
    {
      // Only a freshly delivered image should change, even inside a popover.
      const target=new Image(), untouched=new Image(), holder=document.createElement('span');
      holder.hidden=true;
      holder.append(target,untouched);
      document.body.append(holder);
      const file=id=>db.set+'-h'+id+'.png', key=file(db.heroes[0].id);
      target.src=baseImage+key+'?v=0';target.hidden=true;
      untouched.src=baseImage+file(db.heroes[1].id)+'?v=0';
      const rev=artRev, original=untouched.src;
      const update=(set,version,names)=>receive({type:'art',data:{set,version,catalogAsset:db.catalogAsset,names}});
      update(db.set+1,db.version,[key]);
      update(db.set,'wrong',[key]);
      update(db.set,db.version,['../other.png']);
      check.iconResume=artRev===rev&&target.hidden;
      update(db.set,db.version,[key]);
      check.iconResume&&=artRev===rev+1&&!target.hidden&&target.src.endsWith(key+'?v='+artRev)&&
        untouched.src===original&&holder.isConnected;
      holder.remove();
    }
    const shelfOpen=()=>q('#teamShelf').matches(':popover-open');
    const mainList=()=>q('#openMains').click();
    const scheme=mode=>q('#appearanceModes [value="'+mode+'"]').click();
    const currentScheme=()=>document.documentElement.dataset.scheme;
    check.gameFirst=!shelfOpen()&&!q('#teamShelf').clientWidth&&q('#openMains').clientWidth>0&&
      q('#coachRail').clientWidth>q('#content').clientWidth&&q('#matchStandby').clientHeight>0&&
      q('#gameGoals input:checked').value===Settings.goal;
    mainList();
    check.gameFirst&&=shelfOpen()&&q('#openMains').getAttribute('aria-expanded')==='true'&&
      q('#openMains').popoverTargetElement===q('#teamShelf');
    const fullShelfHeight=q('#teamShelf').clientHeight;
    check.loaded=all('article').length;
    check.boardOrder=all('#list .card').map(el=>el.dataset.id);
    check.mainListReady=q('#title').textContent==='主玩阵容'&&q('#libraryQuery').hidden&&q('#filters').hidden&&!!q('.mainIntro');
    check.mainCaptions=hasCaption('#scanTarget','识别阵容')&&hasCaption('#importCode','导入码')&&
      hasCaption('.assistantBtn','对局工具')&&hasCaption('#mainActions [data-do=buildTeam]','AI 构筑')&&
      hasCaption('#list .card [data-do=mainToggle]','加入主玩')&&hasCaption('#settingsButton','设置');
    {
      const c=Lineup.find(check.boardOrder[0]);
      q('.card [data-do=mainToggle]').click();
      const added=Mains.has(c)&&all('#list .card').length===1&&result[0].c===c;
      check.mainCaptions&&=hasCaption('.card [data-do=mainFix]','固定主玩')&&hasCaption('.card [data-do=mainToggle]','移除主玩');
      q('.card [data-do=mainFix]').click();
      const pinnedMain=added&&Mains.pinned(c)&&!boardNow().lock&&q('#sub').textContent.includes('固定主玩');
      await snap('mainPool');
      check.gameFirst&&=q('#teamShelf').clientHeight<=fullShelfHeight&&q('#openMains').dataset.count==='1'&&
        (innerHeight<680||q('#teamShelf').clientHeight<fullShelfHeight);
      q('.mainIntro [data-do=mainFix]').click();
      q('.card [data-do=mainToggle]').click();
      check.mainPool=pinnedMain&&!Mains.has(c)&&!Mains.fixed&&all('#list .card').length===check.loaded;
    }
    {
      const guide={...db.comps.find(c=>!c.conditions.length&&c.heroes.every(h=>!h.heroType)),kind:'guide'};
      const record={id:'12345678900',list:Mains.stamp(guide)};
      const state={entries:[record],fixed:record.id};
      const data={...db,provider:'datatft',comps:[guide]};
      const [offer]=Mains.replacements(data,state);
      check.mainUpdate=offer?.candidate===guide&&offer.fixed&&
        !Mains.replacements({...data,comps:[guide,{...guide,compId:'987654321'}]},state).length&&
        !Mains.has(guide)&&!Mains.fixed&&!boardNow().lock;
    }
    const version=q('footer #appVersion');
    check.appVersion=version.textContent;
    const versionFits=()=>{
      const box=version.getBoundingClientRect();
      return box.width>0&&box.left>=0&&box.left<30&&innerHeight-box.bottom<16&&
        box.right<q('#source').getBoundingClientRect().left&&version.scrollWidth<=version.clientWidth+1;
    };
    check.versionFits=versionFits();
    check.brand=[document.title,q('.brand b').textContent];
    check.logo=q('.brand img').naturalWidth;
    check.portraits=all('.face img').filter(i=>i.naturalWidth>0).length;
    check.screen=[screen.width,screen.height,devicePixelRatio];
    check.initial=[innerWidth,innerHeight];
    check.first=q('article h2').textContent;
    const win=window.__TAURI__.window.getCurrentWindow();
    check.caption=all('.windowButtons button').length;
    const captionControls=()=>{
      const bar=q('header').getBoundingClientRect(),group=q('.windowButtons');
      const buttons=all('.windowButtons button');
      return group.getAttribute('data-tauri-drag-region')==='false'&&
        q('#settingsButton').getBoundingClientRect().right<=group.getBoundingClientRect().left&&
        buttons.every(b=>{
          const box=b.getBoundingClientRect();
          return name(b)&&box.width>=36&&box.top===bar.top&&box.bottom>=bar.bottom-2&&
            b.querySelector('svg[aria-hidden=true]')&&
            document.elementFromPoint(box.left+box.width/2,box.top+2)===b;
        })&&document.elementFromPoint(innerWidth-2,2)===q('#closeWindow');
    };
    check.captionControls=captionControls();
    check.visibleRows=all('article').filter(el=>el.getBoundingClientRect().bottom<=q('#list').getBoundingClientRect().bottom+1).length;
    q('[data-do=closeMains]').click();
    check.gameFirst&&=!shelfOpen()&&q('#openMains').getAttribute('aria-expanded')==='false';
    check.draggable=q('header').getAttribute('data-tauri-drag-region');
    check.captionVisible=q('#closeWindow').getBoundingClientRect().width>30;
    const toggleSettings=()=>q('#settingsButton').click();
    const pane=name=>q('.settingsSide [data-pane="'+name+'"]').click();
    const setPreferences=(delay,goal)=>{
      toggleSettings();
      q('#interval').value=String(delay);
      q('#interval').dispatchEvent(new Event('change',{bubbles:true}));
      q('#goals input[value="'+goal+'"]').click();
      toggleSettings();
    };
    const glassStyle=()=>all('#appearanceModes input').length===3&&
      ['header','.coachDesk','#matchTarget','.gamePrefs'].every(s=>getComputedStyle(q(s)).backdropFilter.includes('blur('))&&
      getComputedStyle(q('header nav')).boxShadow.includes('inset')&&
      getComputedStyle(q('.coachScene')).pointerEvents==='none'&&
      getComputedStyle(q('#gameGoals input:checked').parentElement,'::before').pointerEvents==='none';
    const hudMain=q('.railHead [data-do=hud]');
    const coachSize=q('#coachScale');
    const typeface=q('#typeface');
    const changeFace=value=>{
      typeface.value=value;
      typeface.dispatchEvent(new Event('change',{bubbles:true}));
    };
    const setWindowScale=value=>{
      coachSize.value=value;
      coachSize.dispatchEvent(new Event('input',{bubbles:true}));
      if(q('#coachPercent').value!==coachSize.value+'%')throw Error('缩放读数未更新');
      coachSize.dispatchEvent(new Event('change',{bubbles:true}));
    };
    const hudSynced=on=>q('#hudEnabled').checked===on&&localStorage.getItem('hudEnabled')===(on?'yes':'no')&&
      hudMain.getAttribute('aria-pressed')===String(on)&&hudMain.dataset.glyph==='pin'&&
      hudMain.dataset.tip.includes(on?'点击关闭':'在游戏内置顶');
    check.oneCoach=all('button[data-do=hud]').length===1&&all('[data-do=scanTarget]').length===1&&
      !q('#mini,#autoMini,#dockPeek,.railFoot,[data-do=mini],[data-do=dock],[data-do=fold],[data-do=dockOpen]');
    const rosterKey='buddyGameRosters1:'+db.set;
    if(!sessionStorage.getItem('buddySettingsReload')){
      if(['uiSounds','cueSounds','speakTips','corgiVoice'].some(id=>q('#'+id).checked))throw Error('首次运行默认静音');
      q('#uiSounds').click();q('#cueSounds').click();q('#corgiVoice').click();
      if(!q('#autoAppUpdate').checked)throw Error('首次运行应开启自动检查');
      q('#autoAppUpdate').click();
      if(!q('#appDownloadSources [value=auto]').checked)throw Error('默认应自动选择下载源');
      q('#appDownloadSources [value=gh-proxy]').click();
      // An existing file wins on reload, even over a damaged legacy key.
      await RosterFile.save(db.set-1,[],['mine-reload']);
      localStorage.setItem(rosterKey,'{');
      localStorage.setItem('yikeTheme','jade'); // old installations keep their other preferences
      if(document.documentElement.dataset.appearance!=='system')throw Error('首次应跟随系统');
      scheme('light');if(currentScheme()!=='light')throw Error('浅色切换失败');
      scheme('dark');
      localStorage.setItem('autoMini','yes');
      receive({type:'coachDetailed',data:true});
      receive({type:'coachPosition',data:{x:12000,y:49500}});
      setPreferences(3000,'safe');
      if(typeface.value!=='yahei')throw Error('首次运行应使用微软雅黑');
      changeFace('round');
      if(!q('#motion').checked)throw Error('首次运行应遵循系统动效偏好');
      q('#motion').click();
      if(coachSize.value!=='100'||q('#coachPercent').value!=='100%')throw Error('首次运行的置顶窗口应为 100%');
      localStorage.setItem('coachText','78');
      if(!q('#hudEnabled').checked)hudMain.click();
      hudMain.click();
      sessionStorage.setItem('buddySettingsReload','yes');
      location.reload();
      return;
    }
    sessionStorage.removeItem('buddySettingsReload');
    check.appearance=currentScheme()==='dark'&&q('#appearanceModes [value=dark]').checked&&
      localStorage.getItem('appearance')==='dark'&&getComputedStyle(document.documentElement).colorScheme==='dark';
    scheme('system');
    check.appearance&&=currentScheme()===(matchMedia('(prefers-color-scheme: dark)').matches?'dark':'light');
    scheme('dark');
    const feedback=q('#openMains');
    const animating=(el,id)=>el.getAnimations().some(a=>a.id===id);
    Motion.pulse(feedback);
    check.motionRestored=!q('#motion').checked&&document.documentElement.dataset.motion==='off'&&
      !animating(feedback,'pulse');
    q('#motion').click();
    const moving=!matchMedia('(prefers-reduced-motion: reduce)').matches;
    const responds=moving&&!document.hidden;
    Motion.pulse(feedback);
    check.motionFeedback=localStorage.getItem('motion')==='on'&&
      document.documentElement.dataset.motion===(moving?'on':'off')&&
      animating(feedback,'pulse')===responds;
    q('#motion').click();
    check.motionFeedback&&=!animating(feedback,'pulse');
    q('#motion').click();
    const faceOf=sel=>getComputedStyle(q(sel)).fontFamily;
    check.typePreference=!typeface.closest('.prefRow').querySelector('small')&&!typeface.hasAttribute('aria-describedby')&&
      typeface.value==='round'&&faceOf('#railTitle').includes('Buddy Action')&&
      faceOf('#deskSummary').includes('Buddy Text')&&localStorage.getItem('typeface')==='round';
    for(const [id,family] of [['sans','Buddy Sans'],['deng','DengXian'],['serif','Noto Serif SC'],['yahei','Microsoft YaHei UI']]){
      changeFace(id);
      check.typePreference&&=localStorage.getItem('typeface')===id&&faceOf('#railTitle').includes(family)&&
        faceOf('#typeface').includes(family)&&faceOf('#deskSummary').includes(family)&&coachSize.value==='91';
      if(id==='sans'){
        const [loaded]=await document.fonts.load('550 21px "Buddy Sans"','史密奇');
        check.typePreference&&=loaded?.status==='loaded';
      }
    }
    check.updatePrefRestored=!q('#autoAppUpdate').checked&&localStorage.getItem('autoAppUpdate')==='no'&&
      q('#appDownloadSources [value=gh-proxy]').checked&&localStorage.getItem('appDownloadSource')==='gh-proxy';
    check.rosterReload=!RosterFile.problem&&RosterFile.season(db.set-1).imported[0]==='mine-reload'&&
      localStorage.getItem(rosterKey)==='{'&&Roster.count===0;
    check.singleGlass=glassStyle()&&localStorage.getItem('yikeTheme')==='jade';
    check.glassPrimary=getComputedStyle(q('#start')).backgroundImage;
    check.hudRestored=hudSynced(false)&&q('#rapidShop').disabled&&q('#fieldMarks').disabled;
    const uiSound=q('#uiSounds'),matchSound=q('#cueSounds'),corgiVoice=q('#corgiVoice');
    const voice=q('#speakTips'),voicePreview=q('#voicePreview'),quickVoice=q('[data-pref=speakTips]');
    const hasVoice=!voicePreview.disabled;
    check.voiceCatalog=voice.disabled&&quickVoice.disabled&&
      q('#gameVoiceState').textContent===(hasVoice?'':'待收录')&&
      q('#voiceHint').textContent.includes(hasVoice?'仍可试听':'待收录');
    check.soundSettings=uiSound.checked&&corgiVoice.checked&&matchSound.checked&&matchSound.disabled&&
      !voice.checked&&q('[data-pref=cueSounds]').disabled;
    uiSound.click();corgiVoice.click();
    check.modeRestored=localStorage.getItem('coachDetailed')==='yes';
    check.dragRestored=JSON.parse(localStorage.getItem('coachPosition'))?.x===12000;
    check.coachScale=coachSize.value==='91'&&localStorage.getItem('coachScale')==='91'&&
      coachSize.min==='50'&&coachSize.max==='150'&&coachSize.step==='1';
    for(const percent of ['50','123','150']){
      setWindowScale(percent);
      check.coachScale&&=localStorage.getItem('coachScale')===percent&&hudSynced(false)&&
        coachSize.getAttribute('aria-valuetext')===percent+'%'&&localStorage.getItem('coachDetailed')==='yes'&&
        JSON.parse(localStorage.getItem('coachPosition')).x===12000;
    }
    q('#resetCoachScale').click();
    check.coachScale&&=localStorage.getItem('coachScale')==='100'&&q('#coachPercent').value==='100%'&&hudSynced(false);
    check.prefRestored=interval===3&&boardNow().goal==='safe'&&q('#goals input:checked').value==='safe';
    q('#gameGoals input[value=win]').click();
    check.deskControls=Settings.goal==='win'&&q('#goals input:checked').value==='win'&&
      q('[data-pref=rapidShop]').disabled&&q('[data-pref=fieldMarks]').disabled&&!q('#gamePrefsHint').hidden;
    setPreferences(2000,'balance');
    check.deskControls&&=q('#gameGoals input:checked').value==='balance';
    toggleSettings();
    const logSwitch=q('#matchLog');
    if(logSwitch.checked){logSwitch.click();await pause(120);}
    logSwitch.click();await pause(120);
    check.matchLogging=logSwitch.checked&&!logSwitch.disabled&&q('#matchLogHint').textContent.includes('已开启')&&
      q('#openLogs').getAttribute('aria-label').includes('日志');
    logSwitch.click();await pause(120);
    check.matchLogging=check.matchLogging&&!logSwitch.checked&&q('#matchLogHint').textContent.includes('本机');
    const overlaySwitch=q('#hudEnabled'),rapid=q('#rapidShop');
    if(!overlaySwitch.checked)overlaySwitch.click();
    if(!rapid.checked)rapid.click();
    overlaySwitch.click();
    check.overlayOff=hudSynced(false)&&rapid.disabled&&q('#fieldMarks').disabled&&localStorage.getItem('hudEnabled')==='no';
    overlaySwitch.click();rapid.click();rapid.click();
    check.overlayOn=hudSynced(true)&&!rapid.disabled&&!q('#fieldMarks').disabled&&rapid.checked&&localStorage.getItem('rapidShop')==='yes';
    check.soundSettings&&=matchSound.checked&&!matchSound.disabled;
    matchSound.click();
    for(const id of ['uiSoundPreview','cueSoundPreview','voicePreview','corgiVoicePreview'])q('#'+id).click();
    check.voiceCount=hasVoice?Number(q('#voiceSample').textContent.split('/').pop()):0;
    check.voiceCatalog&&=voice.disabled===!hasVoice&&quickVoice.disabled===!hasVoice&&
      (hasVoice?/^「.+」 · 1\/[1-8]$/.test(q('#voiceSample').textContent):!q('#voiceSample').textContent);
    check.soundSettings&&=q('#uiSoundSample').textContent.includes('点击按钮')&&
      q('#cueSoundSample').textContent.includes('买牌')&&
      !uiSound.checked&&!corgiVoice.checked&&!matchSound.checked&&!voice.checked;
    check.settingsLabels=all('.settingsSide [data-pane]').map(b=>b.textContent.trim());
    check.versionFits=check.versionFits&&versionFits();
    await snap('preferences');
    toggleSettings();
    await pause(250);
    check.hudMain=!!hudMain.clientWidth&&await hover(hudMain);
    hudMain.click();
    check.hudMain=check.hudMain&&hudSynced(false)&&await hover(hudMain);
    hudMain.click();
    check.hudMain=check.hudMain&&hudSynced(true)&&rapid.checked;
    for(const input of all('#matchStandby [data-pref]')){
      const pref=q('#'+input.dataset.pref),initial=pref.checked;
      input.click();
      if(input===quickVoice&&!hasVoice){
        check.deskControls&&=input.disabled&&pref.disabled&&!input.checked&&!pref.checked;
        continue;
      }
      check.deskControls&&=!input.disabled&&pref.checked!==initial&&input.checked===pref.checked;
      pref.click();
      check.deskControls&&=pref.checked===initial&&input.checked===initial;
    }
    check.modeRestored=check.modeRestored&&localStorage.getItem('coachDetailed')==='yes';
    receive({type:'coachDetailed',data:false});
    check.modeRestored=check.modeRestored&&localStorage.getItem('coachDetailed')==='no'&&hudSynced(true);
    check.dragRestored=check.dragRestored&&JSON.parse(localStorage.getItem('coachPosition'))?.y===49500;
    receive({type:'coachPosition',data:null});
    check.dragRestored=check.dragRestored&&JSON.parse(localStorage.getItem('coachPosition'))===null&&hudSynced(true);
    check.unified=!!q('#settingsPage #sync')&&!!q('#settingsPage #forgetSamples')&&!!q('#settingsPage #interval')&&
      !q('.railSettings,#moreRead,#themeSwitch,[data-coach=knowledge],[data-coach=settings],[data-do=help]')&&
      !q('#coachRail').textContent.includes('知识库')&&!q('.railFoot')&&!q('main [data-do=once]');
    q('#maxWindow').click();
    await pause(530);
    check.maximized=[await win.isMaximized(),name(q('#maxWindow')),innerWidth,innerHeight,getComputedStyle(q('.cards')).gridTemplateColumns];
    check.captionControls&&=captionControls()&&!!q('#maxWindow path');
    q('#maxWindow').click();
    await pause(530);
    check.restoredSize=[innerWidth,innerHeight,name(q('#maxWindow'))];
    check.captionControls&&=captionControls()&&!q('#maxWindow path')&&!!q('#maxWindow rect');
    q('#minWindow').click();
    await submit({type:'smokeRestore'});
    await pause(600);
    check.demoRemoved=!q('[data-do="demo"]')&&!/示例棋盘/.test(document.body.textContent);
    audit();await snap('main');
    scheme('light');await snap('daylight');
    check.appearance&&=currentScheme()==='light'&&getComputedStyle(document.documentElement).colorScheme==='light';
    scheme('dark');
    const sources=all('footer .dataCredits a');
    const groupedCredits=()=>{
      const info=q('footer .dataCredits #source');
      if(!info||!/局.*同步/.test(info.textContent))return false;
      const box=info.getBoundingClientRect(),gap=sources[0].getBoundingClientRect().left-box.right;
      return box.left>innerWidth/2&&gap>0&&gap<100;
    };
    check.creditsGrouped=groupedCredits();
    const opened=[];
    const stopLinks=await window.__TAURI__.event.listen('buddy-message',ev=>{
      if(ev.payload.type==='smokeLink')opened.push(ev.payload.data);
    });
    check.creditsTip=await hover(sources[0]);leave(sources[0]);
    for(const link of sources)link.click();
    for(let i=0;i<20&&opened.length<sources.length;i++)await pause(25);
    stopLinks();
    check.sourceLinks=opened.sort();
    check.creditPlacement=innerWidth-sources.at(-1).getBoundingClientRect().right<30&&
      innerHeight-sources[0].getBoundingClientRect().bottom<12;
    check.tooltip=await hover(q('#settingsButton'));await snap('buttons');leave(q('#settingsButton'));
    check.tooltip=check.tooltip&&q('#buttonTip').hidden;
    document.dispatchEvent(new KeyboardEvent('keydown',{key:'Tab',bubbles:true}));
    q('#start').focus();
    check.focusTip=!q('#buttonTip').hidden&&q('#buttonTip').textContent===name(q('#start'));
    q('#start').blur();document.dispatchEvent(new PointerEvent('pointerdown',{bubbles:true}));
    toggleSettings();q('#forgetSamples').click();
    check.confirmReset=name(q('#forgetSamples')).includes('再次点击')&&!q('#buttonTip').hidden;
    check.settingCaptions=hasCaption('#forgetSamples','确认清除')&&hasCaption('#openLogs','打开日志目录');
    pane('help');check.confirmReset=check.confirmReset&&!q('#forgetSamples').dataset.yes;
    await snap('help');toggleSettings();
    const coach=k=>q('[data-coach="'+k+'"]').click();
    const switchPage=k=>q('.coachTabs [data-coach="'+k+'"]').click();
    coach('overview');await snap('coach');
    check.local=q('#coachHome').textContent;
    check.idle=!q('#railEmpty').hidden&&q('#railLog').childElementCount===0&&!q('#coachHome .decision')&&!q('#coachHome .sources')&&!q('#coachHome').textContent.includes(check.first);
    switchPage('gear');audit();await snap('gear');
    check.gear=all('[data-coach=dropGear]').length;
    q('[data-coach="addGear"]').click();
    check.gearPlus=all('[data-coach=dropGear]').length;
    all('[data-coach=dropGear]').at(-1).click();
    switchPage('hex');
    Object.values(db.hex).slice(0,3).forEach((name,i)=>q('#hex'+i).value=name);
    coach('rate');audit();await snap('hex');check.hex=all('[data-coach=take]').length;
    coach('autoHex');
    q('#chosenHex').value='投资++';coach('addHex');
    check.manualHex=boardNow().augments.includes('30009')&&boardNow().funds.protect===80&&
      q('.coachPane').textContent.includes('未满 80 金先不花，攒够后只用超出的部分');
    q('[data-coach=dropHex][data-id="30009"]').click();
    check.manualHex=check.manualHex&&boardNow().funds.protect===0;
    switchPage('rivals');coach('saveRival');audit();await snap('rivals');check.rivalCount=all('[data-coach=dropRival]').length;
    coach('dropRival');
    switchPage('board');q('#number-gold').value='37';coach('applyNumbers');check.gold=boardNow().economy.gold;coach('restore');
    q('[data-do=close]').click();
    check.toolPages=all('.coachTabs button').map(b=>b.dataset.coach);
    toggleSettings();pane('ai');
    const api=q('#apiSettings');
    check.coachSettings=!q('.settingsSide [data-pane=knowledge]')&&!!q('#aiPane #knowledgePane')&&
      !api.open&&!q('#aiBase').clientWidth&&api.querySelector('summary').textContent.includes('大模型 API 设置')&&
      q('#aiEnabled').clientWidth>0&&q('#guideBook').clientWidth>0;
    const experts=all('#guideCards .guideCard');
    check.guideCatalog=experts.length>=12&&experts.some(e=>e.textContent.includes('小嗨'))&&
      experts.every(e=>e.querySelector('button[data-coach="ref"]')?.dataset.id.startsWith('https://'));
    await snap('coachSettings');
    const searchGuide=(text,scope)=>{
      q('#guideScope').value=scope;
      q('#guideSearch').value=text;
      q('#guideSearch').dispatchEvent(new Event('input',{bubbles:true}));
      return all('#guideCards .guideCard');
    };
    const streaks=searchGuide('连胜','general');
    const author=searchGuide('兔子解说','general');
    const season=searchGuide('','season');
    check.guideFilters=streaks.some(el=>el.textContent.includes('抢人口'))&&author.length>1&&
      author.every(el=>el.textContent.includes('兔子解说'))&&season.every(el=>el.querySelector('.seasonal'))&&
      !searchGuide('未知策略占位','').length;
    const original=searchGuide('连胜','general')[0];
    const expected=original.querySelector('p').textContent,link=original.querySelector('[data-coach=ref]').dataset.id;
    original.querySelector('[data-memory=copy]').click();
    check.guideCopy=q('#memoryBody').value===expected&&!q('#memoryTeam').value;
    q('#memoryBody').value='先核对升人口的补位';
    q('#memoryEditor [type=submit]').click();
    check.guideCopy&&=!q('#personalBook').hidden&&q('#noteCards [data-coach=ref]')?.dataset.id===link;
    q('#knowledgePane input[value=guides]').click();
    q('#guideCards [data-memory=copy]').click();
    check.reopenStrategy=q('#memoryHeading').textContent==='编辑策略'&&q('#memoryBody').value==='先核对升人口的补位';
    q('#memoryEditor [type=submit]').click();
    check.reopenStrategy&&=all('#noteCards [data-memory=edit]').length===1;
    q('#noteCards [data-memory=delete]').click();q('#noteCards [data-memory=delete]').click();
    q('#knowledgePane input[value=guides]').click();
    check.guideCopy&&=q('#guideCards p').textContent===expected&&searchGuide('','').length===experts.length;
    check.strategyIcon=hasCaption('#addMemory','新建策略')&&!!q('#addMemory [data-art=strategyAdd] image')&&
      q('#addMemory').scrollWidth<=q('#addMemory').clientWidth+1;
    q('#addMemory').click();
    q('#memoryName').value='保血';q('#memoryBody').value='先核对前排';q('#memoryWhen').value='low';
    q('#memoryEditor [type=submit]').click();
    const remembered=Notebook.match(db.comps[0],{economy:{hp:25}}).some(n=>n.title==='保血');
    q('#noteCards [data-memory=edit]').click();q('#memoryBody').value='先补前排';q('#memoryEditor [type=submit]').click();
    const savedMemory=remembered&&q('#noteCards').textContent.includes('先补前排')&&
      !Notebook.match(db.comps[0],{economy:{hp:65}}).some(n=>n.title==='保血');
    await snap('notebook');
    q('#noteCards [data-memory=toggle]').click();
    check.notebook=savedMemory&&!Notebook.match(db.comps[0],{economy:{hp:25}}).some(n=>n.title==='保血');
    q('#noteCards [data-memory=delete]').click();q('#noteCards [data-memory=delete]').click();
    q('#knowledgePane input[value=source]').click();
    const profiles=all('#lookupHits .routeList .sourceRow');
    const heroGroup=q('#lookupHits [data-section="弈子"]');
    check.seasonSections=!!heroGroup&&!heroGroup.open&&!heroGroup.querySelector('.sourceRow')&&
      !q('#lookupHits>section,#lookupHits [data-section="版本公告"],#lookupHits .sourceRow small')&&
      !profiles.some(el=>el.querySelector('strong').textContent.endsWith(' · 阵容运营'))&&
      hasCaption('#lookupHits .routeList [data-memory=copy]','编辑策略');
    if(heroGroup){
      heroGroup.open=true;await pause(300);
      check.seasonSections&&=heroGroup.querySelectorAll('.sourceRow').length===16&&!heroGroup.querySelector('[data-memory]');
      heroGroup.querySelector('[data-more]')?.click();await pause(280);
      check.seasonSections&&=heroGroup.querySelectorAll('.sourceRow').length===32;
    }
    check.routeCatalog=profiles.length===db.comps.length&&new Set(profiles.map(el=>el.querySelector('p')?.textContent)).size===db.comps.length;
    q('#lookup').value='兔子解说';q('#lookup').dispatchEvent(new Event('input',{bubbles:true}));await pause(380);
    check.guideSearch=q('#lookupHits .sourceRow')?.textContent.includes('兔子解说');
    q('#lookup').value='';q('#lookup').dispatchEvent(new Event('input',{bubbles:true}));await pause(380);
    const catalog=q('#lookupHits .strategyList');
    if(catalog)catalog.open=true;
    check.strategyCatalog=!!catalog&&catalog.querySelectorAll('.sourceRow').length>=12&&
      !catalog.querySelector('button[data-coach="ref"]')&&catalog.textContent.includes('低血稳场');
    q('#lookup').value='低血稳场';q('#lookup').dispatchEvent(new Event('input',{bubbles:true}));await pause(370);
    check.strategySearch=!!q('#lookupHits .strategyList[open] [data-memory=copy]')&&
      !q('#lookupHits .strategyList .sourceRow small')&&q('#lookupHits .strategyList').textContent.includes('低血稳场');
    q('#lookup').value='凯尔';q('#lookup').dispatchEvent(new Event('input',{bubbles:true}));await pause(370);
    check.seasonReadOnly=!!q('#lookupHits [data-section="弈子"] .sourceRow')&&!q('#lookupHits [data-section="弈子"] [data-memory]');
    const model=(phase,detail,extra={})=>receive({type:'visionStatus',data:{set:db.set,phase,detail,...extra}});
    const features=q('#visionFeatures'),coverage=q('#visionCoverage'),roster=db.heroes.slice(0,3);
    const listed=(identityIds,withdrawnIds)=>model('ready','已内置 · 随应用更新',{identityIds,withdrawnIds});
    listed();
    const verified=!features.hidden&&features.textContent.includes('已选强化图标')&&features.textContent.includes('部分弈子身份');
    check.visionReady=!q('#visionRow button,#visionRow progress')&&q('#visionStatus').textContent.includes('随应用更新')&&q('#lookup').value==='凯尔';
    listed(roster.map(h=>h.id));
    const validCoverage=!coverage.hidden&&coverage.querySelector('summary').textContent.includes('3 / '+db.heroes.length)&&roster.every(h=>q('#visionNames').textContent.includes(h.name)&&q('#visionNames').textContent.includes(h.price+' 费'));
    const withdrawn=q('#visionWithdrawn');
    listed([roster[0].id,roster[1].id],[roster[2].id]);
    const paused=!withdrawn.hidden&&withdrawn.textContent.includes(roster[2].name)&&
      !q('#visionNames').textContent.includes(roster[2].name)&&coverage.querySelector('summary').textContent.includes('2 / '+db.heroes.length);
    listed(roster.map(h=>h.id),[roster[0].id]);
    const disjoint=withdrawn.hidden&&!withdrawn.textContent;
    coverage.open=true;
    listed([roster[0].id,roster[0].id]);
    const noDuplicate=coverage.hidden&&!coverage.open&&!q('#visionNames').textContent;
    listed([roster[0].id,'missing']);
    check.visionCoverage=validCoverage&&paused&&disjoint&&noDuplicate&&coverage.hidden&&withdrawn.hidden&&!withdrawn.textContent;
    listed(roster.map(h=>h.id));
    model('error','内置文件缺失或损坏',{set:db.set+1});
    const current=!coverage.hidden&&!features.hidden&&q('#visionStatus').textContent.includes('随应用更新');
    model('incompatible','内置模型与当前赛季资料不匹配，使用基础识别');
    const mismatch=features.hidden&&coverage.hidden&&q('#visionStatus').textContent.includes('基础识别');
    listed(roster.map(h=>h.id));
    model('error','内置文件缺失或损坏，请用完整安装包或便携包修复');
    check.visionClassifiers=verified&&current&&mismatch&&features.hidden&&coverage.hidden&&q('#visionStatus').textContent.includes('修复');
    listed(roster.map(h=>h.id));
    audit();check.lookups=all('#lookupHits .sourceRow').length;await snap('knowledge');
    // Only this local fixture may receive commands. The native smoke build
    // separately rejects all external update operations.
    const visible=id=>q('#'+id).getClientRects().length>0;
    const active=id=>visible(id)&&!q('#'+id).disabled;
    const exerciseAppUpdate=async narrow=>{
      const calls=[],row=q('#appUpdateRow'),bar=q('#appUpdateProgress'),notes=q('#appUpdateNotes');
      const sources=all('#appDownloadSources input'),route=q('#appDownloadRoute');
      const selected=()=>sources.find(el=>el.checked)?.value;
      const choose=value=>sources.find(el=>el.value===value).click();
      const status=()=>q('#appUpdateStatus').textContent;
      const click=id=>q('#'+id).click();
      const sent=(type,source)=>{
        const batch=calls.splice(0);
        return batch.length===1&&batch[0].type===type&&batch[0].source===source&&Object.keys(batch[0]).length===(source?2:1);
      };
      const current=check.appVersion.replace(/^v/,'');
      const patchAfter=version=>version.replace(/\d+$/,patch=>String(Number(patch)+1));
      const next=current.replace(/-(alpha|beta)$/,''),later=patchAfter(next);
      const packageName=version=>'GoldenSpatulaBuddy-v'+version+'-Windows-x64';
      const update=(phase,extra={})=>receive({type:'appUpdate',data:{
        phase,current,installed:true,version:'',notes:'',name:'',size:0,received:0,message:'',playing:false,...extra
      }});
      const literal='<em data-update-test>修复 & 优化</em>';
      const markdown='## 阵容与复盘\n\n- **切换页面**时保留对局进度。\n- 自定义阵容单独保存到 `profile/rosters.json`。\n\n### 更新方式\n\n安装前请保存改动。';
      const release={version:next,name:packageName(next)+'-Setup.exe',size:2048,notes:markdown,checkedAt:Date.now()};
      const body=q('.settingsBody');
      let rejectRequest;
      const mock=(type,data,onError)=>{calls.push({type,...data});rejectRequest=onError;};
      AppUpdates.init(mock);
      try{
        pane('data');
        if(calls.length||!visible('sync')||!visible('visionRow')||visible('appUpdateRow'))throw Error('数据和应用更新应独立');
        check.settingCaptions&&=hasCaption('#sync','同步数据')&&!q('#visionRow button,#visionRow progress');
        if(!narrow){
          await snap('dataSettings');
          const prior=q('#source').textContent,team=q('#matchTarget').innerHTML;
          receive({type:'progress',data:'同步赛季资料'});
          receive({type:'syncIssue',data:{message:'稍后再试',retryAt:Math.floor(Date.now()/1000)+300}});
          receive({type:'progress',data:''});
          Settings.refreshData();
          const blocked=visible('syncIssue')&&!active('sync')&&q('#syncIssue').textContent.includes('后可重新同步');
          LibrarySync.ready();
          check.syncRecovery=blocked&&active('sync')&&!visible('syncIssue')&&q('#source').textContent===prior&&
            q('#matchTarget').innerHTML===team&&!calls.length;
          q('#toast').hidden=true;
        }
        click('aboutShortcut');
        if(!sent('appUpdateState')||!visible('appUpdateRow')||visible('visionRow'))throw Error('版本号未直达关于');
        check.settingCaptions&&=hasCaption('#checkAppUpdate','检查更新')&&hasCaption('#openAppRelease','GitHub 发布页');
        const rendered=q('.releaseNotesBody'),auto=q('#autoAppUpdate');
        const reminded=()=>!q('#updateBadge').hidden&&q('#settingsButton').classList.contains('hasUpdate')&&
          q('.settingsSide [data-pane=about]').classList.contains('hasUpdate');
        if(narrow){
          const fits=()=>[body,row,q('#appUpdateStatus'),q('#appDownloadSources'),rendered].every(el=>el.scrollWidth<=el.clientWidth+1);
          const reachable=id=>{
            const el=typeof id==='string'?q('#'+id):id;
            el.scrollIntoView({block:'nearest',behavior:'instant'});
            const r=el.getBoundingClientRect(),box=body.getBoundingClientRect();
            return r.width>0&&r.left>=box.left&&r.right<=box.right+1&&r.top>=box.top-1&&r.bottom<=box.bottom+1&&
              el.contains(document.elementFromPoint(r.left+r.width/2,r.top+r.height/2));
          };
          update('ready',release);
          check.settingCaptions&&=hasCaption('#installAppUpdate','重启并更新')&&hasCaption('#showAppUpdate','打开目录');
          notes.open=true;
          await snap('aboutSmall');
          update('ready',{...release,notes:markdown+'\n\n`'+'LongReleaseNote'.repeat(100)+'`'});
          notes.open=true;
          click('installAppUpdate');
          check.appUpdateFits=visible('appUpdateConfirm')&&fits()&&
            ['openAppRelease','checkAppUpdate','showAppUpdate','installAppUpdate','cancelAppUpdate','confirmAppUpdate'].every(reachable);
          check.appSourceFits=sources.every(el=>!el.disabled&&reachable(el)&&el.parentElement.scrollWidth<=el.parentElement.clientWidth+1);
          body.scrollTop=body.scrollHeight;
          check.appUpdateScroll=Math.abs(body.scrollTop+body.clientHeight-body.scrollHeight)<=1&&
            reachable('autoAppUpdate')&&reachable('checkAppUpdate')&&fits();
          return;
        }
        const autoRequest=enabled=>{
          const batch=calls.splice(0);
          return batch.length===1&&batch[0].type==='autoAppUpdate'&&batch[0].enabled===enabled&&Object.keys(batch[0]).length===2;
        };
        update('idle');
        localStorage.setItem('appDownloadSource','obsolete');
        AppUpdates.init(mock);
        check.appSource=selected()==='auto'&&!calls.length&&q('#appSourceHint').textContent.includes('优先直连');
        AppUpdates.sync();
        check.autoCheck=autoRequest(false)&&!auto.checked;
        auto.click();
        check.autoCheck&&=autoRequest(true)&&localStorage.getItem('autoAppUpdate')==='yes';
        const until=Date.now()+30*60*1000;
        update('error',{retryAt:until});
        click('checkAppUpdate');
        check.updateLimit=!active('checkAppUpdate')&&active('openAppRelease')&&status().includes('后可重试')&&!calls.length;
        update('available',{...release,retryAt:until});
        check.updateLimit&&=active('downloadAppUpdate')&&!active('checkAppUpdate')&&status().includes('后可重试');
        update('available',{...release,retryAt:until,fromIndex:true});
        check.appUpdateIndex=active('downloadAppUpdate')&&!active('checkAppUpdate')&&
          status().includes('发现新版本')&&status().includes('已从项目清单核对');
        update('latest',{retryAt:until,fromIndex:true});
        check.appUpdateIndex&&=!active('checkAppUpdate')&&status().includes('备用清单未列出更新版本')&&status().includes('后可重试')&&!calls.length;
        update('latest',{checkNotice:'备用清单较旧，沿用上次检查结果'});
        check.appUpdateIndex&&=status().includes('沿用上次')&&!status().includes('已是最新版');
        update('available',{...release,checkNotice:'本次检查未完成，沿用上次检查结果'});
        check.appUpdateIndex&&=active('downloadAppUpdate')&&status().includes('沿用上次')&&!status().includes('切换下载源');
        update('error',{retryAt:Date.now()-10});
        check.updateLimit&&=active('checkAppUpdate')&&status().includes('现在可以')&&!calls.length;
        update('idle',{automaticChecking:true});
        check.autoCheck&&=active('checkAppUpdate')&&status().includes('后台')&&!calls.length;
        auto.click();
        check.autoCheck&&=autoRequest(false);
        update('idle');
        auto.click();
        check.autoCheck&&=autoRequest(true);
        click('checkAppUpdate');
        check.appUpdateCheck=sent('checkAppUpdate')&&!active('checkAppUpdate');
        const lateError=rejectRequest;
        update('checking');
        click('checkAppUpdate');
        choose('github');
        check.appSource&&=selected()==='github'&&!calls.length&&q('#appSourceHint').textContent.includes('不经过第三方');
        choose('auto');
        check.appUpdateCheck&&=row.dataset.phase==='checking'&&!active('checkAppUpdate')&&status().includes('正在检查')&&!calls.length;
        update('latest',{version:current});
        lateError('上次检查超时');
        check.appUpdateLatest=active('checkAppUpdate')&&status().includes('已是最新版')&&
          !visible('downloadAppUpdate')&&!visible('installAppUpdate')&&!visible('showAppUpdate');
        update('available',release);
        const label=q('#appUpdateVersion').textContent;
        check.previewUpgrade=current!==next&&label.includes('当前 v'+current)&&label.endsWith('最新 v'+next)&&
          reminded()&&active('downloadAppUpdate');
        update('available',{...release,name:''});
        click('openAppRelease');
        check.appUpdateMissing=!visible('downloadAppUpdate')&&status().includes('发布页')&&sent('openAppRelease');
        update('available',{...release,notes:literal});
        notes.open=true;
        check.appUpdateEscaped=visible('appUpdateNotes')&&rendered.textContent===literal&&!row.querySelector('[data-update-test]');
        update('available',release);
        const versions=q('#appUpdateVersion').textContent;
        check.appUpdateAvailable=active('downloadAppUpdate')&&versions.includes(current)&&versions.includes(next)&&versions.includes('安装版')&&
          status().includes('发现新版本')&&!visible('installAppUpdate')&&!visible('showAppUpdate');
        check.settingCaptions&&=hasCaption('#downloadAppUpdate','下载安装包')&&hasCaption('#skipAppUpdate','跳过此版');
        notes.open=true;
        check.markdown=rendered.querySelector('h2')?.textContent==='阵容与复盘'&&rendered.querySelector('li strong')?.textContent==='切换页面'&&
          rendered.querySelector('li code')?.textContent==='profile/rosters.json'&&getComputedStyle(rendered.querySelector('li code')).display==='inline'&&!!rendered.querySelector('h3')&&
          !rendered.textContent.includes('##')&&!rendered.textContent.includes('`')&&!rendered.textContent.includes('**');
        check.notifyUpdate=reminded()&&visible('appUpdateCheckedAt')&&q('#appUpdateCheckedAt').textContent.includes('上次检查')&&
          active('skipAppUpdate')&&versionFits()&&!calls.length;
        await snap('about');
        click('skipAppUpdate');
        check.skipUpdate=!reminded()&&active('downloadAppUpdate')&&q('#skipAppUpdate').textContent==='恢复提醒'&&
          localStorage.getItem('skipAppVersion')===next&&!calls.length;
        update('available',{...release,version:later});
        check.skipUpdate&&=reminded();
        update('available',release);
        check.skipUpdate&&=!reminded();
        click('skipAppUpdate');
        check.skipUpdate&&=reminded()&&!calls.length;
        update('available',{...release,playing:true});
        check.notifyUpdate&&=!reminded()&&!calls.length;
        update('available',release);
        notes.open=true;
        const heading=rendered.querySelector('h2');
        click('downloadAppUpdate');
        check.appUpdateDownload=sent('downloadAppUpdate','auto')&&!active('downloadAppUpdate');
        update('downloading',{...release,downloadSource:'github',received:512,bytesPerSecond:230});
        choose('gh-proxy');
        check.appSource&&=sources.every(el=>el.disabled)&&selected()==='auto'&&!route.hidden&&route.textContent.includes('GitHub');
        check.appUpdateDownload&&=status().includes('25% · 512\u00a0B / 2\u00a0KB · 230\u00a0B/s');
        check.markdown&&=notes.open&&heading.isConnected&&heading===rendered.querySelector('h2');
        check.appUpdateDownload&&=visible('appUpdateProgress')&&bar.value===25&&bar.max===100&&
          !active('checkAppUpdate')&&!active('downloadAppUpdate')&&!visible('installAppUpdate');
        update('downloading',{...release,size:0,received:512,switchedSource:true,downloadSource:'gh-proxy'});
        check.appSource&&=route.textContent.includes('切换至 GH-Proxy')&&selected()==='auto'&&!calls.length;
        check.appUpdateDownload&&=visible('appUpdateProgress')&&!bar.hasAttribute('value')&&!status().includes('/s');
        check.appCancelDownload=active('cancelAppDownload')&&hasCaption('#cancelAppDownload','取消下载');
        click('cancelAppDownload');click('cancelAppDownload');
        check.appCancelDownload&&=sent('cancelAppUpdate')&&!active('cancelAppDownload');
        update('downloading',{...release,cancelling:true});
        check.appCancelDownload&&=status().includes('正在取消下载')&&!active('cancelAppDownload')&&sources.every(el=>el.disabled);
        update('available',release);
        check.appCancelDownload&&=!visible('cancelAppDownload')&&active('downloadAppUpdate')&&
          sources.every(el=>!el.disabled)&&hasCaption('#downloadAppUpdate','下载安装包')&&!calls.length;
        choose('gh-proxy');
        click('downloadAppUpdate');
        check.appCancelDownload&&=sent('downloadAppUpdate','gh-proxy')&&q('#appSourceHint').textContent.includes('仅通过 GH-Proxy');
        update('available',{...release,message:'写入更新包失败，请检查可用空间'});
        check.appSource&&=hasCaption('#downloadAppUpdate','重新下载')&&status().includes('可用空间')&&!status().includes('切换下载源');
        update('available',{...release,downloadSource:'gh-proxy',message:'下载中断'});
        check.appSource&&=status().includes('切换下载源');
        check.appSource&&=status().includes('下载中断')&&hasCaption('#downloadAppUpdate','重新下载')&&
          route.textContent.includes('上次下载源 · GH-Proxy')&&sources.every(el=>!el.disabled);
        for(const input of sources.filter(el=>el.value!=='auto')){
          input.focus();
          input.click();
          check.appSource&&=document.activeElement===input&&!calls.length&&localStorage.getItem('appDownloadSource')===input.value;
          click('downloadAppUpdate');
          check.appSource&&=sent('downloadAppUpdate',input.value)&&route.hidden;
          rejectRequest('请求失败');
          check.appSource&&=status().includes('请求失败')&&active('downloadAppUpdate')&&sources.every(el=>!el.disabled);
        }
        choose('auto');
        const portable={...release,installed:false,name:packageName(next)+'.zip'};
        update('available',portable);
        check.appUpdatePortable=q('#appUpdateVersion').textContent.includes('便携版')&&
          active('downloadAppUpdate')&&name(q('#downloadAppUpdate')).includes('便携');
        update('ready',portable);
        click('showAppUpdate');
        check.appUpdatePortable&&=active('showAppUpdate')&&!visible('installAppUpdate')&&!visible('appUpdateProgress')&&
          status().includes('解压')&&status().includes('保留')&&sent('showAppUpdate');
        check.appUpdateKeepsData=['profile','webview','data','models'].every(dir=>status().includes(dir));
        update('ready',release);
        click('installAppUpdate');
        const confirming=()=>visible('appUpdateConfirm')&&q('#installAppUpdate').getAttribute('aria-expanded')==='true';
        check.appUpdateInstall=active('showAppUpdate')&&confirming()&&q('#appUpdateWarning').textContent.includes('退出')&&!calls.length;
        check.restartUpdate=hasCaption('#confirmAppUpdate','确认更新')&&status().includes('无需操作安装向导')&&
          ['原目录','自动重新打开','保留阵容和设置'].every(t=>q('#appUpdateWarning').textContent.includes(t));
        click('cancelAppUpdate');
        check.appUpdateInstall&&=!visible('appUpdateConfirm')&&!calls.length;
        click('installAppUpdate');
        pane('help');pane('about');
        check.appUpdateLocal=sent('appUpdateState')&&!visible('appUpdateConfirm');
        click('installAppUpdate');
        update('ready',{...release,version:later,name:packageName(later)+'-Setup.exe'});
        check.appUpdateInstall&&=!visible('appUpdateConfirm')&&!calls.length;
        update('ready',release);
        click('installAppUpdate');
        check.appUpdateBlocked=confirming();
        update('ready',{...release,playing:true});
        click('installAppUpdate');
        check.appUpdateBlocked&&=!visible('appUpdateConfirm')&&!active('installAppUpdate')&&status().includes('对局')&&!calls.length;
        update('ready',release);
        check.appUpdateInstall&&=active('installAppUpdate')&&!visible('appUpdateConfirm');
        click('installAppUpdate');click('confirmAppUpdate');click('confirmAppUpdate');
        check.appUpdateInstall&&=sent('installAppUpdate')&&row.dataset.phase==='installing'&&!active('checkAppUpdate');
        check.appSource&&=sources.every(el=>el.disabled);
        check.restartUpdate&&=status().includes('自动重新打开');
        update('error',{message:literal});
        check.appUpdateEscaped&&=status().includes(literal)&&!row.querySelector('[data-update-test]');
        check.appUpdateRetry=active('checkAppUpdate')&&name(q('#checkAppUpdate')).includes('重试')&&!visible('appUpdateConfirm');
        click('checkAppUpdate');
        check.appUpdateRetry&&=sent('checkAppUpdate');
        rejectRequest('本地请求失败');
        check.appUpdateRetry&&=row.dataset.phase==='error'&&status().includes('本地请求失败')&&active('checkAppUpdate');
        update('idle');
        check.appUpdateIdle=row.dataset.phase==='idle'&&active('checkAppUpdate')&&!status().includes(literal)&&
          q('#appUpdateVersion').textContent==='当前 v'+current+' · 安装版'&&
          ['downloadAppUpdate','cancelAppDownload','installAppUpdate','showAppUpdate','appUpdateNotes','appUpdateConfirm','appUpdateProgress'].every(id=>!visible(id));
        audit();
      }finally{
        update('idle',{installed:undefined});
        notes.open=false;
        body.scrollTop=0;
        AppUpdates.init();
        pane('data');
      }
    };
    await exerciseAppUpdate(false);
    const artStatus=detail=>receive({type:'art',data:{set:db.set,version:db.version,catalogAsset:db.catalogAsset,names:[],detail}});
    const stage='正在获取对局统计 · api.datatft.com';
    receive({type:'progress',data:stage});
    artStatus('阵容已可用，后台补充图标 24/298');
    check.syncPending=q('#sync').disabled&&!q('#dataPane').hidden&&q('#sync').getAttribute('aria-busy')==='true'&&
      visible('syncProgress')&&q('#syncProgress').textContent===stage;
    receive({type:'progress',data:''});
    check.backgroundArt=active('sync')&&q('#sync').getAttribute('aria-busy')==='false'&&
      q('#syncProgress').textContent.includes('24/298')&&visible('dataStatus');
    artStatus('');
    check.backgroundArt&&=!visible('syncProgress')&&!q('#progress').textContent;
    pane('ai');api.querySelector('summary').click();audit();await snap('settings');
    check.configVisible=!!q('#aiKey').clientWidth&&!q('#aiEnabled').checked;
    check.settingCaptions&&=hasCaption('[data-coach=fetchModels]','获取模型')&&hasCaption('[data-coach=testConfig]','测试连接')&&
      hasCaption('[data-coach=saveConfig]','保存设置');
    q('#aiModel').value='unsaved';q('#aiKey').value='placeholder';
    api.open=false;pane('data');pane('ai');check.draft=!api.open&&q('#aiModel').value==='unsaved'&&q('#aiKey').value==='placeholder';
    api.open=true;toggleSettings();check.discarded=!api.open&&!q('#aiKey')&&!q('#lookup').value&&!q('main').hidden;
    const guideOpen=()=>!q('#guide').hidden&&!q('#list').clientWidth&&!q('main').inert&&!dialog.open;
    const guideName=()=>q('#guideName')?.textContent;
    const guideBack=()=>tab==='live'?mainList():q('#guideBar [data-do=guideBack]').click();
    const closeHero=()=>q('#dialog .heroProfile [data-do=close]').click();
    const initialCode=db.comps.find(c=>c.gameCode);
    q('#importCode').click();
    for(let i=0;i<30&&!boardNow().lock;i++)await pause(35);
    check.codeBeforeMatch=guideOpen()&&boardNow().lock===initialCode.compId&&guideName()===initialCode.name&&
      !q('#matchPanel')&&!q('#railEmpty').hidden&&!q('#railLog').childElementCount;
    q('#guideBar [data-coach=lock]').click();guideBack();
    const kayle=db.comps.find(c=>c.name==='五杀摇滚');
    const kayleCard=q('article[data-id="'+kayle.compId+'"]');
    kayleCard.querySelector('button[data-do=hero][data-id="4558"]').click();
    check.fromList=dialog.open&&!shelfOpen()&&q('.heroProfile h2').textContent.includes('凯尔');
    const watch=q('.heroProfile [data-do=watch]');
    watch.click();
    check.watch=Coach.watching('4558')&&watch.classList.contains('watching')&&name(watch).includes('取消');
    watch.click();check.watch=check.watch&&!Coach.watching('4558');
    check.heroGate=!!q('.heroProfile [data-task="4558"]')&&!q('.heroProfile .missionToggle');
    check.kayleItems=all('.heroItem').map(el=>el.dataset.item);
    check.kayleStats=all('.heroStats b').map(el=>el.textContent);
    check.recipes=all('.heroItem .recipe img').length;
    check.popular=all('.heroPopular img').length;
    closeHero();
    q('article button[data-id="3554"][data-do=hero]').click();
    check.versionGear=dialog.open&&q('.heroTitle h3').textContent==='版本推荐出装'&&all('.heroItem').length===3;
    closeHero();
    q('article').click();
    check.guideOpen=guideOpen()&&guideName()===check.first&&tabFits('library')&&!shelfOpen()&&!boardNow().lock;
    {
      const provider=db.provider, original=db.comps, previous=q('#guide').dataset.comp;
      const extras=db.heroes.filter(h=>!kayle.heroes.some(x=>x.heroId===h.id)).slice(0,4).map(h=>h.id);
      const sample={...kayle,kind:'guide',steps:[],compId:'987261006'};
      const render=ids=>{
        sample.opening=ids.map((heroId,i)=>({heroId,position:'1,'+(i+1)}));
        Guide.open(sample.compId);
        return q('#compRoute').textContent;
      };
      try{
        db.provider='datatft';db.comps=[...original,sample];
        check.openingGuide=render(['4558',...extras.slice(1)]).includes('成型也用')&&
          !!q('#compRoute [data-do=hero][data-id="4558"][aria-label*="前期与成型共用"]')&&
          all('.guidePlay .battle [data-do=hero]').length===4&&!q('#stage')&&
          render(extras).includes('全部用于过渡')&&!render([extras[0],extras[0]]).includes('全部用于过渡')&&
          !q('.guidePlay .battle')&&!boardNow().lock;
      }finally{
        db.comps=original;
        if(provider===undefined)delete db.provider;else db.provider=provider;
        Guide.open(previous);
      }
    }
    if(db.set===19){
      q('.guideSummary .ruleIcon').click();
      check.guideRules=!!q('#guide .traitRules details[open] p');
      q('#guide .traitRules details[open] summary').click();
      q('#guideScroll').scrollTop=0;
    }
    audit();check.origins=all('.origin').map(el=>el.textContent);
    check.roleFaces=!!q('.compRoute .rolePair button[data-do="hero"]')&&!!q('.compRoute .routeItem');
    q('.reason summary').click();
    check.reason=q('.reason').open && q('.reason p').textContent.includes('人口过渡样本');
    q('.reason summary').click();
    check.steps=all('[data-do=stage]').length;
    q('[data-do=stage][data-id="2"]').click();
    check.six=all('#stage .face').length;
    check.slots=all('.hex').length;
    await snap('detail');
    q('#stage button[data-do=hero]').click();
    check.stageHero=dialog.open&&!!q('.heroProfile');
    closeHero();
    q('#guideScroll').scrollTop=320;
    const before=q('#guideScroll').scrollTop;
    q('#guide .guideBuild .hex button').click();
    check.hexHero=dialog.open&&!!q('.heroProfile');
    closeHero();
    check.keepGuide=guideOpen()&&q('#guideScroll').scrollTop===before&&q('#stage .active').dataset.id==='2';
    q('nav [data-id=review]').click();
    q('nav [data-id=library]').click();
    check.guideReturn=tabFits('library')&&guideOpen()&&guideName()===check.first&&!boardNow().lock&&
      q('#guideScroll').scrollTop===before&&q('#stage .active')?.dataset.id==='2';
    q('nav [data-id=library]').click();
    q('#sort').value='avg';q('#sort').dispatchEvent(new Event('change'));
    q('#list').scrollTop=305;
    const libraryOffset=q('#list').scrollTop;
    q('nav [data-id=review]').click();
    q('nav [data-id=library]').click();
    check.libraryReturn=tabFits('library')&&q('#sort').value==='avg'&&libraryOffset>0&&q('#list').scrollTop===libraryOffset;
    q('#sort').value='fit';q('#sort').dispatchEvent(new Event('change'));
    q('#list').scrollTop=0;
    Guide.open(check.boardOrder[0]);
    q('#guideScroll').scrollTop=0;
    q('#guideBar [data-do=guideJump]').click();
    check.jumpBuild=q('#guideScroll').scrollTop>0;
    await snap('buildGuide');
    q('#guide .equipline button').click();check.equipHero=dialog.open&&!!q('.heroProfile');closeHero();
    check.guideReturn&&=!q('#guideBar [data-coach=lock]');
    q('nav [data-id=live]').click();
    Guide.open(check.boardOrder[0]);
    q('#guideBar [data-coach=lock]').click();
    check.lockGuide=guideOpen()&&boardNow().lock===q('#guide').dataset.comp&&q('#guideBar [data-coach=lock]').getAttribute('aria-pressed')==='true';
    q('#guideBar [data-coach=lock]').click();
    q('nav [data-id=library]').click();
    guideBack();
    q('#list').scrollTop=345;
    const top=q('#list').scrollTop;
    q('article [data-do=detail]').click();guideBack();
    check.listTop=top>0&&q('#list').scrollTop===top;
    q('#list').scrollTop=0;

    q('article').click();await snap('glassGuide');
    guideBack();

    await snap('glassList');
    q('nav [data-id=live]').click();
    Guide.back();
    await pause(75);
    const usesYahei=selector=>/^"?Microsoft YaHei UI"?,/.test(faceOf(selector));
    check.unifiedFonts=['#typeface','#appVersion','#version','#source','.dataCredits a','header nav button',
      '#railRound','#deskSummary b','#railTitle','#railState','article .tier','article .stat strong'].every(usesYahei);
    check.minimized=document.body.dataset.minimized;
    const keeper=q('#railEmpty .coachMascot');
    const pose=()=>q('#coachRail').dataset.pose;
    const portrait=q('#railTitle .coachMascot');
    const blinking=el=>getComputedStyle(el.querySelector('.coachRest')).animationName==='blink';
    const activeAction=async(el,action)=>{
      if(!moving||document.hidden)return !el.dataset.action;
      for(let i=0;i<80&&!el.dataset.action;i++)await pause(25);
      const canvas=el.querySelector('canvas');
      return el.dataset.action===action&&getComputedStyle(canvas).visibility==='visible'&&
        getComputedStyle(el.querySelector('.coachBody')).visibility==='hidden'&&
        canvas.width===canvas.height&&canvas.width>0;
    };
    check.mascotMotion=pose()==='idle'&&(!moving||document.hidden?!keeper.dataset.action:
      blinking(keeper)||['march','hop','cheer'].includes(keeper.dataset.action));
    check.corgi=check.logo>=256&&q('.brand img').src===q('.appIdentity img').src&&q('.brand img').src.endsWith('/mark.png')&&
      keeper.querySelector('.coachBody').src.endsWith('/corgi.png')&&all('#railEmpty .coachMascot img').every(img=>img.naturalWidth>=img.clientWidth*2)&&
      !!q('#matchTarget img.targetIcon')?.naturalWidth&&all('#railEmpty :is(button,[tabindex],[role=button])').every(el=>
        el.matches('button[data-retry][data-do=sync][hidden]')&&!el.closest('.coachMascot')&&!el.getClientRects().length)&&
      !q('#railTitle .coachMascot').clientWidth&&getComputedStyle(keeper).pointerEvents==='none';
    check.pinIdle=!!q('.coachGlass').clientHeight&&!!keeper.clientWidth&&
      q('#emptyHint').textContent.includes('已置顶')&&q('.coachGlass').scrollWidth<=q('.coachGlass').clientWidth+1;
    {
      const rail=q('#coachRail'),still=keeper.querySelector('.coachNap');
      const waitFor=async predicate=>{
        for(let i=0;i<140&&!predicate();i++)await pause(25);
        return predicate();
      };
      const isAsleep=()=>rail.hasAttribute('data-asleep')&&!keeper.dataset.action&&
        getComputedStyle(still).visibility==='visible'&&getComputedStyle(keeper.querySelector('.coachBody')).visibility==='hidden';
      const animate=moving&&!document.hidden;
      Motion.coach('paused');
      const dropped=!animate||await waitFor(()=>keeper.dataset.action==='nap');
      const slept=await waitFor(isAsleep);
      Motion.coach('idle');
      const woke=!animate||await waitFor(()=>keeper.dataset.action==='wake');
      const ready=await waitFor(()=>!rail.hasAttribute('data-asleep')&&!keeper.dataset.action);
      let salutes=0;
      Motion.locked(()=>salutes++);
      const saluted=await activeAction(keeper,'salute');
      Motion.cancelLock();
      q('#motion').click();
      Motion.coach('paused');
      check.corgiTransitions=dropped&&slept&&woke&&ready&&saluted&&salutes===1&&
        isAsleep()&&still.naturalWidth===600&&keeper.querySelectorAll('.coachDream i').length===3;
      Motion.coach('idle');
      q('#motion').click();
    }
    check.expanded=[innerWidth,innerHeight,document.body.className];
    check.glassExpanded=glassStyle();

    toggleSettings();await snap('settingsExpanded');toggleSettings();
    coach('overview');await snap('glassOverview');q('[data-do=close]').click();

    check.captionAfterPin=q('#closeWindow').getBoundingClientRect().width>30;
    check.decoration=await submit({type:'smokeDecorations'}).then(()=>document.body.dataset.decorated);
    toggleSettings();pane('help');
    check.noHelpHints=!q('#helpPane').hidden&&!/Ctrl\s*\+|快捷键/i.test(q('#helpPane').textContent);
    const coachHelp=q('#helpPane').textContent;
    check.hudHelp=['深色不透明','边缘和柯基栏','拖动时加深','只有柯基栏接收点击'].every(t=>coachHelp.includes(t))&&
      !coachHelp.includes('移开后恢复半透明');
    document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));
    check.escape=!dialog.open&&!q('main').inert&&!q('main').hidden&&q('#settingsPage').hidden;
    q('[data-do=clear]').click();
    q('[data-do=tab][data-id=library]').click();
    check.libraryFull=tabFits('library');
    check.motionFeedback&&=animating(q('#content'),'arrival')===(moving&&!document.hidden);
    check.mainCaptions&&=libraryTools()&&hasCaption('#list .card [data-do=mainToggle]','加入主玩');
    await snap('libraryView');
    check.libraryFull&&=libraryTools(true);
    audit();check.library=all('article').length;
    {
      const [a,b]=all('#list .card').map(el=>el.dataset.id).filter(id=>!Lineup.find(id).conditions.length);
      const toggle=id=>q('#list [data-do=mainToggle][data-id="'+id+'"]');
      const priorLock=boardNow().lock;
      check.mainPriority=toggle(a).dataset.glyph==='mainAdd'&&toggle(a).querySelector('img').naturalWidth>0;
      toggle(a).click();toggle(b).click();
      check.mainPriority&&=toggle(a).dataset.glyph==='mainRemove'&&toggle(b).getAttribute('aria-pressed')==='true'&&
        !q('#list .mainOrder,#list [data-do=mainMove]');
      toggle(a).closest('article').click();
      check.mainPriority&&=guideOpen()&&!q('#guideBar .mainOrder')&&hasCaption('#guideBar [data-do=mainToggle]','移除主玩');
      guideBack();showTab('live');mainList();
      const order=id=>toggle(id).closest('article').querySelector('.mainOrder');
      check.mainPriority&&=shelfOpen()&&order(a).querySelector('b').textContent==='1'&&order(b).querySelector('b').textContent==='2';
      order(b).querySelector('.up').click();
      check.mainPriority&&=order(b).querySelector('b').textContent==='1'&&order(b).querySelector('.up').disabled&&
        Mains.entries()[0].compId===b&&JSON.parse(localStorage.getItem('buddyMains1:'+db.set)).entries[0].id===b;
      showTab('library');
      check.mainPriority&&=!q('#list .mainOrder')&&!!toggle(b).querySelector('img.actionArt');
      toggle(b).click();toggle(a).click();
      check.mainPriority&&=!Mains.entries().length&&boardNow().lock===priorLock;
    }
    q('#search').value='烈娜塔'; q('#search').dispatchEvent(new Event('input'));
    check.search=all('article').length;
    q('article').click();
    check.libraryGuide=guideOpen()&&guideName().includes('护卫');
    check.libraryFull&&=tabFits('library');
    document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));
    toggleSettings();toggleSettings();
    check.restoreLibrary=tab==='library'&&q('#search').value==='烈娜塔'&&all('article').length===check.search;
    check.libraryFull&&=tabFits('library');
    q('#search').value=''; q('#search').dispatchEvent(new Event('input'));
    filterLibrary('other');check.noCode=all('article').length;
    q('article').click();check.noCodeGuide=guideOpen()&&!!q('#guideBar button[disabled]')&&!!q('#guideBar [data-do=mainToggle]')&&!q('#guideBar [data-coach=lock]');
    const reference=Lineup.find(q('#guide').dataset.comp),beforeEdit=Roster.count;
    q('#guideBar [data-do=editRoster]').click();
    check.copyRoster=!q('#searchBox').hidden&&q('#rosterHeading').textContent.includes('另存')&&
      all('#rosterFaces [data-unit]').length===E.playable(reference).length&&q('#rosterApply').hidden;
    q('#rosterClose').click();
    check.copyRoster=check.copyRoster&&Roster.count===beforeEdit;
    guideBack();
    q('[data-do=tab][data-id=live]').click();
    q('#boardToggle').click();
    check.coachHomeLayout=check.coachHomeLayout&&!q('#boardDrawer').hidden&&q('#boardToggle').getAttribute('aria-expanded')==='true';
    q('[data-do=pick][data-id=trait]').click();audit();q('[data-do=close]').click();
    q('[data-do=pick][data-id=hero]').click();audit();check.choices=all('#choices .hero').length;await snap('pick');
    const fees=all('.costs [data-do=cost]');
    const highest=Math.max(...db.heroes.map(h=>h.price));
    fees.at(-1).click();
    check.pickFees=fees.length===new Set(db.heroes.map(h=>h.price)).size+1&&
      Number(fees.at(-1).dataset.id)===highest&&fees.at(-1).classList.contains('active')&&
      all('#choices .hero').length===db.heroes.filter(h=>h.price===highest).length;
    fees[0].click();
    check.pickFees=check.pickFees&&all('#choices .hero').length===db.heroes.length;
    q('#pickerInput').value='凯尔';q('#pickerInput').dispatchEvent(new Event('input'));
    q('#choices button[data-do=hero]').click();
    check.pickHero=dialog.open&&q('.heroProfile h2').textContent.includes('凯尔');
    closeHero();
    check.pickHero=check.pickHero&&dialog.open&&q('#pickerInput').value==='凯尔'&&all('#choices .hero').length===1;
    q('[data-do=unit][data-id="4558"]').click();
    q('[data-do=close]').click();await pause(200);
    check.manual=guideName();
    check.manualGuide=guideOpen();
    q('#board .boardPiece .heroHit').click();
    check.sideHero=dialog.open&&!!q('.heroProfile')&&boardNow().units.includes('4558');closeHero();
    q('#board .pieceChange').click();check.sideRemove=!boardNow().units.includes('4558');
    q('[data-do=clear]').click();
    if(!q('#boardDrawer').hidden)q('#boardToggle').click();
    check.coachHomeLayout=check.coachHomeLayout&&q('#boardDrawer').hidden;
    await snap('restored');
    q('[data-do=live]').click();
    await pause(550);
    check.started=live;
    check.liveIcon=q('#start').dataset.glyph==='pause'&&name(q('#start'))==='暂停识别';
    check.notRunning=signal;
    toggleUnit('4558',true);
    check.emptyMessage=await fromClipboard();
    check.keptLive=live && boardNow().units.includes('4558');
    check.badImageMessage=await fromClipboard();
    check.keptLive=check.keptLive && live && boardNow().units.includes('4558');
    q('[data-do=clear]').click();
    // A previous automatic match must not obscure the new preview.
    const earlier=db.comps.find(c=>c.gameCode&&c.compId!==kayle.compId);
    Guide.open(earlier.compId,boardNow(),true);
    check.previewPrevious=guideName()===earlier.name;
    q('nav [data-id=review]').click();
    check.goodMessage=await fromClipboard();
    check.imported={resolution:res,title:guideName(),units:auto.units,shop:auto.shop,source};
    check.previewFollow=tabFits('live')&&guideName()===Coach.current().r.c.name&&!boardNow().lock;
    check.stopped=!live;
    check.liveIcon=check.liveIcon&&q('#start').dataset.glyph==='play'&&name(q('#start'))==='恢复识别';
    const held=JSON.stringify(boardNow());
    check.previewLocal=q('#railState').textContent==='本地预览'&&!!q('.roundGroup .local')&&!q('.roundGroup .ai');
    await snap('preview');
    coach('overview');switchPage('rivals');
    coach('scout');coach('cancelScout');
    receive({type:'rival',data:{request:0,units:auto.units,traits:auto.traits,round:auto.round}});
    const noLateScout=!q('[data-coach="dropRival"]');
    coach('scoutPaste');
    for(let n=0;n<30&&!q('[data-coach="dropRival"]');n++)await pause(80);
    check.scoutSeparated=noLateScout&&all('[data-coach="dropRival"]').length===1&&JSON.stringify(boardNow().units)===JSON.stringify(JSON.parse(held).units);
    q('[data-do=close]').click();
    q('[data-do=clear]').click();
    const fixture=await new Promise((ok,fail)=>{
      const img=new Image();img.onload=()=>ok(img);img.onerror=()=>fail(Error('fixture'));
      img.src='http://portrait.localhost/fixture.png';
    });
    fixture.style.cssText='position:fixed;inset:0;width:100vw;height:100vh;z-index:1200;object-fit:fill;background:black;';
    document.body.append(fixture);
    const gameSize=async(layout,fit='fill')=>{
      fixture.style.objectFit=fit;
      await submit({type:'smokeBoard',layout});
      await pause(360);
    };
    await gameSize('hd');await snap('boardHD');
    await gameSize('letter','contain');await snap('boardLetter');
    await gameSize('native');await snap('boardNative');
    await gameSize('pillar','contain');await snap('boardPillar');
    await gameSize();
    await snap('board');
    // The 2K crown and gem occupy 42 px *above* the card rail. Its
    // lower edge and slot centers must stay fixed as the badge grows upward.
    check.slimHud=check.board.hud?.caption[0]===401&&check.board.hud.caption[1]===106&&
      check.board.hud.shopHeight===42&&check.board.hud.aligned;
    const {alpha=[],rimAlpha=[]}=check.board.hud||{};
    const [idleRim,focusedRim,exitRim]=rimAlpha;
    check.hudInteraction=check.board.hud?.dragged&&alpha.length===3&&alpha.every(a=>a===255)&&
      rimAlpha.length===3&&idleRim>0&&idleRim<255&&focusedRim===255&&exitRim===idleRim;
    check.pcPlate=check.board.hud?.glass&&check.board.hud?.mascot>=12&&check.board.hud?.compact&&check.board.hud?.plans===3;
    fixture.remove();await pause(320);
    check.recommendation=guideName();
    await submit({type:'smokeResize',width:check.initial[0]});await pause(360);
    q('[data-do=clear]').click();
    const unidentified=check.board.frame.pieces.map(p=>({...p,name:null}));
    // A dragged unit obscures the last cell. Keep the position but never
    // offer a mixed portrait through either calibration entry point.
    unidentified.push({name:null,slot:8,x:730,y:640,star:0,confidence:0,preview:'',feature:[]});
    receive({type:'frame',data:{source:'clipboard',frame:{...check.board.frame,units:[],pieces:unidentified}}});
    const thumbs=all('.clipPositions .cropCheck');
    check.clipThumbs=!q('#boardDrawer').hidden&&thumbs.length===3&&thumbs.every(t=>t.firstChild.getContext('2d').getImageData(0,0,1,1).data[3]===255)
        &&!boardNow().units.length&&!q('.roundGroup .ai');
    thumbs[1]?.click();
    const blockedCrop=all('.unitCrop').at(-1);
    check.clipEdit=dialog.open&&!!q('#bodyName')&&q('.unitCrop.selected button')?.dataset.id==='1'&&
      blockedCrop?.textContent.includes('备战 9')&&!blockedCrop.querySelector('button,canvas');
    if(dialog.open)q('[data-do=close]').click();
    receive({type:'frame',data:{source:'clipboard',frame:{...check.board.frame,shop:['4558'],units:[],
      economy:{...check.board.frame.economy,gold:0}}}});
    const lowCash=q('.isCurrent .local').textContent;
    check.noFunds=lowCash.includes('金币不足')&&lowCash.includes('还差 4 金')&&!lowCash.includes('商店可拿')&&
      !boardNow().units.includes('4558')&&!q('.isCurrent .ai');
    clearBoard();render(true);
    check.previewClosed=q('#boardDrawer').hidden;
    // Inspect the actual WebView -> native payload on each turn. A zero
    // wallet is a reading, while an unverified streak must stay absent.
    const matchesBrief=(brief,level,hp,gold,streak='')=>{
      const readings=brief?.scene?.split(/\s*·\s*/)||[];
      const expected=[level+'级',hp+'血',gold+'金',streak].filter(Boolean);
      const lines=[brief?.why,brief?.compare,brief?.next].filter(Boolean);
      return readings.length===expected.length&&expected.every(t=>readings.includes(t))&&
        !!brief.why&&!!brief.next&&lines.every(t=>!/^\s*(策略|应用|判断|决策)(?:[\s：:·]|$)/.test(t));
    };
    if(db.set===19){
      const taskFrame=missions=>receive({type:'frame',data:{source:'live',frame:{
        ...check.board.frame,round:'3-5',shop:[],units:[],pieces:[],choices:[],missions
      }}});
      const task=()=>boardNow().tasks['4558'];
      receive({type:'live',data:true});
      const lateBoard=db.comps.find(c=>c.name==='卡密95');
      Guide.open(lateBoard.compId);q('#guide [data-coach=lock]').click();
      const opening=(gold,xp=[2,20],shop=['2554','2563'])=>receive({type:'frame',data:{source:'live',frame:{
        ...check.board.frame,round:'2-3',economy:{level:5,hp:100,gold,xp},items:[],units:['1562','1560'],
        pieces:[],shop,traits:{},missions:[],choices:[]
      }}});
      opening(0);
      const early=Coach.current(),compact=Coach.overlayPlan(),pace=compact?.hud?.pace;
      const visible=[compact?.step,compact?.ai,compact?.heading,compact?.brief?.scene,compact?.brief?.why,compact?.brief?.compare,compact?.brief?.next,
        q('.isCurrent .turnPlan summary')?.textContent,early.context.tactics,early.context.local].join(' ');
      check.briefOpening=matchesBrief(compact?.brief,5,100,0)&&!!compact.brief.compare&&
        compact.brief.compare!==compact.brief.why&&compact.brief.compare!==compact.brief.next;
      check.earlySaving=early.route.target===9&&early.play.tempo.upgrade?.threshold===70&&
        early.play.timing.saving===10&&pace?.kind==='plan'&&pace.round==='2-5'&&pace.level===6&&pace.mode==='wait'&&
        !early.play.tempo.roll&&!q('.isCurrent .rollStep')&&!!q('.isCurrent .savings')&&
        compact.watchIds.length>0&&compact.watchIds.every(id=>early.recruits.some(h=>h.heroId===id&&h.price<5))&&
        visible.includes('存到 10 金')&&[compact.brief.why,compact.brief.compare].some(t=>t?.includes('还差 18 经验'))&&
        compact.brief.next.includes('2-5 暂缓升 6')&&!/9 级|70 金/.test(visible)&&
        q('.isCurrent .turnPlan').textContent.includes('成型计划 · 目标 9 级');
      await submit({tempo:compact});
      Timeline.begin();
      check.mascotMotion&&=pose()==='scan'&&!!portrait.clientWidth&&!keeper.clientWidth&&
        await activeAction(portrait,'study');
      Timeline.finish('先留钱，不刷新\n留意当前人口的过渡牌',120,1);
      check.mascotMotion&&=pose()==='match'&&await activeAction(portrait,'hop');
      q('#motion').click();
      check.mascotMotion&&=!portrait.dataset.action&&!blinking(portrait)&&
        getComputedStyle(portrait.querySelector('canvas')).visibility==='hidden';
      q('#motion').click();
      check.earlySaving=check.earlySaving&&q('.isCurrent .savings')?.textContent.includes('0 → 10')&&
        !!q('.isCurrent .ai')&&!q('.isCurrent .upgradeBudget')?.textContent.includes('70');
      opening(10);
      check.savingRefresh=Coach.current().play.timing.saving===20&&Coach.overlayPlan()?.hud?.pace?.mode==='wait';
      opening(18,[14,20]);
      const upgrade=Coach.overlayPlan()?.hud?.pace;
      check.savingRefresh=check.savingRefresh&&upgrade?.kind==='level'&&upgrade.level===6&&upgrade.now&&!upgrade.seek;
      opening(10,[2,20],[compact.watchIds[0]]);
      check.savingShop=!!Coach.current().r.offer?.budget&&!Coach.overlayPlan()?.hud?.pace;
      const forecastFrame=(fields={})=>receive({type:'frame',data:{source:'live',frame:{
        ...check.board.frame,round:'2-3',economy:{level:5,hp:94,gold:40,xp:[2,20]},
        items:[],shop:[],choices:[],missions:[],traits:{},units:['1550','1559','1562','1563','2550','1558'],
        pieces:['1550','1559','1562','1563','2550','1558'].map((name,i)=>({name,slot:i===5?3:null,
          x:309+i*59,y:i===5?640:317,star:i===5?1:2,confidence:98})),streak:3,...fields
      }}});
      forecastFrame();forecastFrame();
      const planned=Coach.overlayPlan(),nextUnit=planned?.nextFill;
      check.briefForecast=matchesBrief(planned?.brief,5,94,40,'3连胜')&&/20\s*金/.test(planned.brief.compare)&&
        planned.brief.compare!==compact.brief.compare;
      check.forecast=planned?.hud?.pace?.mode==='push'&&nextUnit?.level===6&&nextUnit.id==='1558'&&nextUnit.slot===4&&
        Coach.current().context.streak===3&&planned.brief.next.includes('奥拉夫');
      coach('overview');switchPage('board');
      q('#number-streak').value='-3';coach('applyNumbers');
      const revisedBrief=Coach.overlayPlan()?.brief;
      check.briefRevised=matchesBrief(revisedBrief,5,94,40,'3连败')&&
        !/3\s*连胜/.test([revisedBrief.why,revisedBrief.compare,revisedBrief.next].join(' '))&&
        revisedBrief.next!==planned.brief.next;
      check.manualStreak=boardNow().streak===-3&&boardNow().streakManual&&Coach.overlayPlan()?.hud?.pace?.mode==='wait'&&!Coach.overlayPlan().nextFill;
      coach('restore');q('[data-do=close]').click();
      forecastFrame({round:'2-5',streak:4});
      forecastFrame({round:'2-5',streak:4});
      const revised=Coach.current();
      check.recheck=revised.context.prior_turns.some(p=>p.at==='2-5'&&p.fill==='1558')&&
        revised.play.timing.rush===true&&Coach.overlayPlan()?.nextFill?.id==='1558';
      const bankFrame={round:'2-5',streak:-2,augmentIcons:[['20009','30009']],shop:['1558'],economy:{level:5,hp:85,gold:67,xp:[2,20]}};
      forecastFrame(bankFrame);
      check.iconGuard=!boardNow().investmentGroup;
      forecastFrame(bankFrame);
      check.iconGuard=check.iconGuard&&boardNow().investmentGroup&&boardNow().augments.length===0&&
        Coach.overlayPlan()?.hud?.pace?.kind==='bank'&&Coach.current().context.buyable.length===0&&!!q('.isCurrent .bank');
      const banking=Coach.overlayPlan()?.brief;
      check.briefBank=matchesBrief(banking,5,85,67,'2连败')&&/13\s*金/.test(banking.why)&&
        /80\s*金/.test([banking.compare,banking.next].join(' '))&&
        !/投资\+/.test([banking.why,banking.compare,banking.next].join(' '));
      coach('overview');switchPage('hex');q('[data-coach=take][data-id="30009"]').click();
      check.iconGuard=check.iconGuard&&boardNow().augments.includes('30009')&&!boardNow().investmentGroup;
      q('[data-coach=dropHex][data-id="30009"]').click();
      q('[data-do=close]').click();
      Guide.open(kayle.compId);q('#guide [data-coach=lock]').click();
      taskFrame([{id:'4558',current:3,total:4}]);
      check.panelRead=task().fromPanel&&task().progress==='3/4'&&
        q('.isCurrent .railTask progress')?.value===3&&!q('#guide [data-task="4558"] .missionToggle');
      audit();
      taskFrame([]);
      check.panelHidden=!!task().reading?.stale&&!task().ready;
      taskFrame([{id:'4558',current:4,total:4}]);
      check.panelFull=!!task().full&&!task().ready;
      taskFrame([{id:'4558',done:true}]);
      check.taskRecap=all('.roundStamp span').some(el=>el.textContent.includes('4/4')&&el.textContent.includes('等结算'));
      check.panelDone=task().ready&&!boardNow().units.includes('4558')&&q('.isCurrent .railTask')?.textContent.includes('留 4 金');
      taskFrame([]);
      q('#guide [data-coach=dismissTask]').click();
      check.panelUndo=!task().ready;
      const heart=db.comps.find(c=>c.name==='心之钢'&&c.heroes.some(h=>h.isCarry&&h.heroId==='5552'));
      Guide.open(heart.compId);q('#guide [data-coach=lock]').click();
      const turn={...check.board.frame,round:'3-6',units:['1559','1553','2553'],traits:{心之钢:3},
        items:[],pieces:[],shop:[],missions:[],choices:[],economy:{level:6,hp:77,gold:74,xp:[0,48]}};
      const feed=shop=>receive({type:'frame',data:{source:'live',frame:{...turn,shop}}});
      feed([]);
      const stage=q('.isCurrent .roundPlan');
      const names=all('.isCurrent .stageUnit button').map(el=>el.dataset.id);
      const seek=q('.isCurrent .seekUnits button'),back=q('.isCurrent .returnUnits button');
      check.specificPlan=q('.isCurrent .shortfall')?.dataset.tip.includes('还差 24 金')&&
        name(seek).includes('永恩')&&name(back).includes('厄斐琉斯')&&stage.textContent.includes('局样本')&&
        names.length===6&&names.join()===Coach.current().context.transition.join()&&
        !names.includes('5552')&&q('.isCurrent .local strong').textContent.includes('升 7 级');
      await pause(150);
      check.seekHint=await hover(seek);
      check.visualPlan=all('.isCurrent .stageUnit .owned').length===3&&!!back.querySelector('.locked')&&
        !stage.textContent.includes('永恩')&&!stage.textContent.includes('厄斐琉斯')&&
        all('.isCurrent .planFace').every(el=>el.querySelector('img')&&name(el).includes('查看出装'))&&
        check.seekHint;
      leave(seek);
      const details=q('.isCurrent .turnPlan');
      details.querySelector('summary').click();
      check.expandedPlan=details.open&&details.innerText.includes('永恩')&&details.innerText.includes('厄斐琉斯');
      details.querySelector('summary').click();
      const fitsPlan=()=>all('.isCurrent .roundPlan,.isCurrent .stageUnit,.isCurrent .planLine,.isCurrent .upgradeBudget,.isCurrent .turnPlan summary,.isCurrent .railTask').every(el=>{
        const ok=el.clientWidth>0&&el.scrollWidth<=el.clientWidth+1&&el.scrollHeight<=el.clientHeight+1;
        if(!ok)(check.planBounds??=[]).push([el.className,el.clientWidth,el.scrollWidth,el.clientHeight,el.scrollHeight]);
        return ok;
      });
      check.planGlass=fitsPlan();

      await snap('transition');
      await submit({type:'smokeResize',width:800});await pause(320);
      check.planNarrow=fitsPlan()&&q('.isCurrent .roundPlan').getBoundingClientRect().right<=innerWidth;
      q('.isCurrent .stageUnit button').click();
      check.planHero=dialog.open&&!!q('.heroProfile');closeHero();
      await submit({type:'smokeResize',width:check.initial[0]});await pause(320);

      const groups=all('.roundGroup').length;
      feed(['7553']);feed(['7551']);
      check.ordinaryRefresh=all('.roundGroup').length===groups&&!!q('.isCurrent .roundPlan');
      feed(['4568']);
      check.taskRecruit=Coach.current().primary.includes('永恩')&&q('.isCurrent .shopTarget')?.dataset.unit==='4568'&&
        !boardNow().units.includes('4568')&&Coach.current().context.buyable.includes('4568');
      check.singleBuy=q('.isCurrent .afterBuy')?.textContent.includes('70')&&
        q('.isCurrent .shortfall')?.dataset.tip.includes('永恩后，升 7 级约 48 金，留 50 金还差 28 金')&&
        !q('.isCurrent .seekUnits [data-id="4568"]')&&!boardNow().units.includes('4568');
      const pair={...turn,units:[...turn.units,'4568'],shop:['4568','4568'],pieces:[
        {name:'4568',slot:null,x:250,y:470,star:1,confidence:96},
        {name:'4568',slot:1,x:320,y:734,star:1,confidence:97}
      ]};
      receive({type:'frame',data:{source:'live',frame:pair}});
      check.mergeReady=q('.isCurrent .shopTarget .merge')?.textContent==='2'&&
        all('.isCurrent .shopTarget').length===1&&Coach.current().play.tempo.action.includes('暂不 D');
      receive({type:'frame',data:{source:'live',frame:{...pair,pieces:pair.pieces.slice(0,1)}}});
      check.noShopMerge=!q('.isCurrent .shopTarget .merge');
      audit();
      receive({type:'live',data:false});clearBoard();render(true);
    }
    await submit({type:'smokeApi'});await pause(100);
    toggleSettings();pane('ai');
    q('#aiEnabled').click();
    check.coachSettings&&=api.open&&!Coach.profile().model&&!window.__calls;
    q('#aiBase').value='http://127.0.0.1:'+window.__port+'/v1/chat/completions';
    check.llmFields=all('#aiForm .aiFields input').map(el=>el.id).join()==='aiName,aiBase,aiKey,aiModel'&&
      !q('#aiSeconds')&&!q('#aiForm').textContent.includes('最短间隔');
    const levels=()=>all('#aiReasoningEffort option').map(el=>el.value);
    const chooseLevel=k=>{
      const el=q('#aiReasoningEffort');el.value=k;el.dispatchEvent(new Event('change',{bubbles:true}));
    };
    check.effortGeneric=q('#aiReasoningEffort').value==='auto'&&levels().join()==='auto,default,none,minimal,low,medium,high,xhigh';
    q('#aiModel').value='test';check.unlimited=!q('#aiBudget')&&!q('#aiForm').textContent.includes('每局调用上限');
    if(!q('#aiEnabled').checked)q('#aiEnabled').click();
    coach('saveConfig');await pause(180);
    check.saveUI=q('#aiEnabled').checked&&q('#apiSummary').textContent.includes('test')&&!q('#aiKey').value;
    {
      const first=q('#aiProfile').value,firstBase=q('#aiBase').value;
      const liveSwitch=async()=>{
        q('#aiEnabled').click();
        for(let i=0;i<55&&q('#aiEnabled').disabled;i++)await pause(35);
      };
      q('#aiModel').value='unused';q('#aiKey').value='never-send';api.open=false;
      await liveSwitch();
      check.profileToggle=!q('#aiEnabled').checked&&!q('#aiEnabled').disabled&&
        !api.open&&q('#aiModel').value==='unused'&&q('#aiKey').value==='never-send';
      await liveSwitch();
      check.profileToggle&&=q('#aiEnabled').checked&&!q('#aiEnabled').disabled&&!window.__calls&&
        q('#aiKey').value==='never-send'&&Coach.profile().model==='test'&&!q('#apiSummary').textContent.includes('unused');
      api.open=true;
      const switchTo=async id=>{
        const el=q('#aiProfile');el.value=id;
        el.dispatchEvent(new Event('change',{bubbles:true}));
        for(let i=0;i<35&&el.isConnected;i++)await pause(50);
      };
      coach('newProfile');
      const blank=!q('#aiModel').value&&!q('#aiBase').value&&!q('#aiKey').value;
      q('#aiKey').value='discarded';coach('cancelProfile');
      check.profileDraft=blank&&q('#aiProfile').value===first&&!q('#aiKey').value&&q('#aiModel').value==='test';
      coach('newProfile');
      const listModels=async()=>{
        coach('fetchModels');
        for(let i=0;i<60&&q('[data-coach=fetchModels]').disabled;i++)await pause(60);
      };
      const typeField=(id,text)=>{
        const input=q(id);input.value=text;input.dispatchEvent(new Event('input',{bubbles:true}));
      };
      q('#aiName').value='备用接口';
      q('#aiBase').value='http://127.0.0.1:'+window.__probePort+'/v1';
      q('#aiKey').value='smoke-only';await listModels();
      check.modelsDraft=!q('#aiModels').hidden&&!q('#aiModel').value&&
        all('#aiModels [role=option]').map(el=>el.textContent).join()==='deep/fast:7b,local-alt,local-mini'&&!window.__calls;
      typeField('#aiModel','ALT');
      const press=key=>q('#aiModel').dispatchEvent(new KeyboardEvent('keydown',{key,bubbles:true,cancelable:true}));
      const filtered=all('#aiModels [role=option]:not([hidden])').length===1;
      press('Enter');
      check.modelFilter=filtered&&q('#aiModels').hidden&&q('#aiModel').value==='local-alt';
      check.effortDeclared=levels().join()==='auto,default,low,medium,high';
      chooseLevel('high');
      check.effortDeclared=check.effortDeclared&&q('#aiReasoningHint').textContent.includes('费用');
      coach('toggleModels');press('ArrowDown');press('Enter');
      check.modelKeyboard=q('#aiModel').value==='local-mini';
      check.effortSwitch=levels().join()==='auto,default,none,medium'&&q('#aiReasoningEffort').value==='auto'&&q('.aiReasoning').dataset.fallback==='true';
      coach('toggleModels');q('#modelChoice1').click();
      check.modelPick=q('#aiModel').value==='local-alt';
      check.effortSwitch=check.effortSwitch&&q('#aiReasoningEffort').value==='high';
      typeField('#aiKey','smoke-only');
      check.effortClear=levels().includes('xhigh')&&q('.aiReasoning').dataset.mode==='unknown';
      check.modelClear=q('#aiModels').hidden&&!q('#aiModels').childElementCount;
      coach('saveConfig');await pause(220);
      const alt=q('#aiProfile').value;
      const isAlt=()=>q('#aiProfile').value===alt&&q('#aiName').value==='备用接口'&&
        q('#aiModel').value==='local-alt'&&!q('#aiKey').value&&q('#aiKey').placeholder.includes('已加密');
      check.effortSaved=q('#aiReasoningEffort').value==='high';
      check.profileAdd=alt!==first&&q('#aiProfile').options.length===2&&q('#aiEnabled').checked&&isAlt();
      await switchTo(first);
      check.profileSwitch=q('#aiEnabled').checked&&q('#aiProfile').value===first&&q('#aiBase').value===firstBase&&
        q('#aiModel').value==='test'&&!q('#aiKey').value&&!q('#aiKey').placeholder.includes('已加密');
      check.effortSaved=check.effortSaved&&q('#aiReasoningEffort').value==='auto';
      await switchTo(alt);check.profileSwitch=check.profileSwitch&&isAlt();
      check.effortSaved=check.effortSaved&&q('#aiReasoningEffort').value==='high';
      await listModels();audit();
      const listBox=q('#aiModels').getBoundingClientRect();
      check.modelsSaved=isAlt()&&!q('#aiModels').hidden&&listBox.width>100&&listBox.top>=0&&listBox.bottom<=innerHeight&&
        q('#aiModels [aria-selected=true]')?.textContent==='local-alt';
      await snap('modelPicker');
      press('Escape');
      check.modelsSaved=check.modelsSaved&&q('#aiModels').hidden&&Settings.visible();
      coach('fetchModels');await pause(90);
      const loading=q('[data-coach=fetchModels]').disabled;
      await switchTo(first);await pause(650);
      check.modelsLate=loading&&q('#aiProfile').value===first&&q('#aiModel').value==='test'&&!q('#aiModels').childElementCount;
      await switchTo(alt);
      coach('testConfig');
      for(let i=0;i<60&&q('[data-coach=testConfig]').disabled;i++)await pause(60);
      check.profileProbe=q('#testStatus').textContent.includes('连接成功')&&!window.__calls;
      audit();await snap('profiles');
      // A late connection result must not repaint the other service's form.
      coach('testConfig');await pause(100);
      const probing=q('#testStatus').textContent.includes('正在连接');
      await switchTo(first);await pause(650);
      check.profileLate=probing&&q('#aiProfile').value===first&&q('#aiModel').value==='test'&&!q('#testStatus').textContent;
      await switchTo(alt);
      coach('resetConfig');const confirm=q('[data-coach=resetConfig]').dataset.yes==='1';
      coach('resetConfig');await pause(180);
      check.profileDelete=confirm&&q('#aiProfile').options.length===1&&q('#aiProfile').value===first&&
        q('#aiBase').value===firstBase&&!q('#aiEnabled').checked;
      if(!q('#aiEnabled').checked)await liveSwitch();
    }
    toggleSettings();
    const replies=[],progressSteps=[];
    await window.__TAURI__.event.listen('buddy-message',ev=>{
      if(ev.payload.type==='coachReply')replies.push(ev.payload.data);
      if(ev.payload.type==='coachProgress')progressSteps.push(ev.payload.data.stage);
    });
    const sendMock=f=>receive({type:'frame',data:{source:'live',frame:f}});
    const real=check.board.frame;
    await snap('waiting');
    toggleSettings();pane('ai');
    check.directSettings=!!q('#aiEnabled')?.checked;
    toggleSettings();
    receive({type:'live',data:true});
    sendMock({...real,match:false});
    await pause(200);
    check.noPrematch=!q('#matchPanel')&&!window.__calls&&!q('#railEmpty').hidden&&!q('#railLog').childElementCount&&!q('#railProgress:not([hidden])');
    const replay={...real,replay:true,round:'1-2',units:[],traits:{'花式射手':1,'五杀乐队':1},
      shop:[],economy:{},pieces:[{x:374,y:455,star:1,confidence:0}],choices:[],events:[]};
    sendMock(replay);sendMock(replay);await pause(200);
    check.replayPreview=source==='replay'&&!Coach.inGame()&&!Journal.active()&&!window.__calls&&
      q('#railState').textContent==='回放预览'&&q('#railRound').textContent==='1-2'&&
      q('.isCurrent .local')?.textContent.includes('1 处位置待核对')&&
      !q('.isCurrent .railTask,.railMessage.ai')&&all('.roundGroup').length===1;
    sendMock({...real,match:false,seasonMismatch:16});
    sendMock({...real,match:false,seasonMismatch:16});
    check.seasonGuard=!Coach.inGame()&&!Coach.current()&&!Journal.active()&&!window.__calls&&
      !q('#list .card')&&q('#list').textContent.includes('S16')&&q('#emptyTitle').textContent==='已暂停分析';
    // Add a known field piece only to the loopback marker turn.
    const markedReal={...real,units:['3563'],pieces:real.pieces.map((p,i)=>i?p:{...p,name:'3563',confidence:97})};
    sendMock(markedReal);
    check.briefReview=Coach.overlayPlan()?.brief.phase==='正在核对阵容';
    check.readFirst=!!q('.isCurrent .local')&&!q('.isCurrent .ai')&&all('#railProgress li.done').length===1;
    for(let n=0;n<25&&!q('.isCurrent .compare');n++)await pause(30);
    check.comparing=!!q('.isCurrent .compare')&&all('#railProgress li.done').length===2;
    await snap('loading');
    for(let n=0;n<45&&!replies.length;n++)await pause(60);
    await pause(90);
    check.automatic=window.__calls===2&&window.__clean&&q('.isCurrent .ai strong')?.textContent.includes('先留钱');
    check.reasoningRecord=!!q('.isCurrent .ai .messageMeta small')?.textContent.match(/接口默认|请求.+档|请求(开|关)/);
    check.holdBudget=!q('.isCurrent .projected,.isCurrent .recommended,.isCurrent .spendSummary')&&
      q('.isCurrent .shortfall')?.dataset.tip.includes('还差 22 金')&&
      !q('.isCurrent .turnPlan summary').textContent.includes('买后');
    check.budget=q('.isCurrent .purchase')?.textContent;
    const fieldMark=Coach.overlayPlan()?.mark;
    check.nativeMarker=check.board.hud.markPixel&&['kind','id','row','col'].every(k=>check.board.hud.mark?.[k]===fieldMark?.[k]);
    check.boardMark=fieldMark?.kind==='position'&&fieldMark.id==='3563'&&fieldMark.row===3&&fieldMark.col===2&&
      !!q('.isCurrent .boardCue [data-id="3563"]')&&q('.isCurrent .boardCue').textContent.includes('3 排 2 列')&&
      !!q('#matchPanel .liveGrid > div:nth-child(3) > .aiCell:nth-child(2) [data-id="3563"]');
    {
      // Same structured receipt that is emitted only after the native layer
      // was presented. A wrong target, a late request or a redraw cannot count.
      const plan=Coach.overlayPlan(),row=q('.isCurrent .boardCue .markReceipt');
      const reply={serial:plan.serial,request:plan.markRequest,mark:fieldMark};
      const shown=patch=>receive({type:'markShown',data:{...reply,...patch}});
      shown({request:reply.request+2});
      shown({serial:123456});
      shown({mark:{...fieldMark,row:4}});
      check.markerReceipts=!!reply.request&&reply.request===replies[0]?.request&&row?.textContent==='浮层建议';
      shown({});shown({});
      check.markerReceipts&&=row?.textContent==='浮层已显示'&&q('#gameMarkState').textContent==='本局已标 1 次'&&
        q('#fieldMarkStatus').textContent.includes('已显示 1 次');
    }
    await snap('markerTurn');
    const savedBrief=Coach.overlayPlan()?.brief;
    check.briefReview=check.briefReview&&savedBrief?.phase==='AI 已复核'&&matchesBrief(savedBrief,7,73,52)&&
      !/买后|升级后/.test(savedBrief.next);
    check.done=all('#railProgress li.done').length===3&&q('#railProgress').hidden;
    const count=all('.railMessage').length;
    const beforeFlicker=Coach.current().signature;
    sendMock({...markedReal,traits:{...markedReal.traits,'测试未激活羁绊':0}});
    check.stableTraits=beforeFlicker===Coach.current().signature&&!!q('.isCurrent .ai')&&window.__calls===2;
    toggleSettings();
    sendMock({...markedReal,economy:{...real.economy,timer:9}});await pause(90);
    check.seenOnce=boardNow().readings['4558']?.source==='seen'&&!boardNow().units.includes('4558')&&
      all('.roundGroup').length===1&&!!q('.isCurrent .ai')&&all('.railMessage').length===count;
    check.staySettings=Settings.visible()&&live&&innerWidth===check.initial[0];
    toggleSettings();
    sendMock({...markedReal,economy:{...real.economy,timer:8}});await pause(350);
    check.stayMain=localStorage.getItem('autoMini')==='yes'&&innerWidth===check.initial[0]&&!!q('#coachRail').clientHeight;
    const stats=all('#railVitals span');
    check.railStats=stats.map(el=>el.textContent.trim());
    check.railStatsFit=stats.every(el=>el.querySelector('svg').clientWidth>0&&name(el).includes(el.title))&&
      q('#railVitals').scrollWidth<=q('#railVitals').clientWidth+1;
    check.deduped=window.__calls===2&&q('.isCurrent .ai strong')?.textContent.includes('先留钱')&&count===all('.railMessage').length;
    sendMock({...real,round:'4-3'});
    receive({type:'coachProgress',data:{request:replies[0].request,stage:'purchase',details:{name:'过时来牌',left:10}}});
    receive({type:'coachReply',data:{...replies[0],text:'过时回复'}});
    check.reviewInterrupt=replies[0]?.review?.after===20&&replies[0]?.review?.action==='hold'&&q('#railState').textContent==='分析中';
    check.noStale=!Coach.overlayPlan()?.mark&&!q('.liveGrid .aiCell')&&!q('.isCurrent .ai')&&!q('#railLog').textContent.includes('过时');
    await pause(430);
    q('#railVitals [data-coach=board]').click();await pause(140);
    check.previewCount=all('canvas[data-crop]').length;
    audit();await snap('vision');
    q('[data-do=close]').click();
    for(let n=0;n<58&&replies.length<2;n++)await pause(105);
    await pause(160);
    const buyPlan=Coach.overlayPlan();
    check.briefBuy=buyPlan?.shopHero==='4558'&&buyPlan.brief.phase==='AI 已复核'&&matchesBrief(buyPlan.brief,7,73,52)&&
      buyPlan.brief.why.includes('主力优先')&&/48\s*金/.test(buyPlan.brief.compare)&&
      /1\s*金利息/.test(buyPlan.brief.compare)&&buyPlan.brief.next.includes('买后');
    check.second=window.__calls===3&&window.__clean&&q('.isCurrent .ai strong')?.textContent.includes('拿下凯尔');
    check.linkedBuy=buyPlan.mark?.kind==='shop'&&buyPlan.mark.id==='4558'&&!buyPlan.hud?.change&&
      !!q('.isCurrent .boardCue [data-id="4558"]');
    receive({type:'markShown',data:{serial:buyPlan.serial,request:replies[0]?.request,mark:fieldMark}});
    check.markerReceipts&&=buyPlan.markRequest===replies[1]?.request&&q('#gameMarkState').textContent==='本局已标 1 次'&&
      q('.isCurrent .boardCue .markReceipt')?.textContent==='浮层建议';
    check.rig={replies:replies.slice(),steps:window.__steps.slice(),calls:window.__calls,progressSteps:progressSteps.slice()};
    check.rig.meter=q('#callCount').textContent;
    check.meterHint=!!q('.railHead #callCount')&&await hover(q('#callCount'));
    // The initial focus change in a hidden WebView can dismiss the first hint.
    if(!check.meterHint&&q('.railHead #callCount')){
      leave(q('#callCount'));
      check.meterHint=await hover(q('#callCount'));
    }
    leave(q('#callCount'));
    const coachLayout=()=>{
      const numbers=all('#railVitals span');
      const icons=numbers.length===4&&numbers.every(el=>el.querySelector('svg')?.getBoundingClientRect().width>0&&
        el.getAttribute('aria-label')===el.title+' '+el.textContent&&/^[0-9-]+$/.test(el.textContent));
      const fits=['.railHead','#railVitals','#railLog','.isCurrent .ai','.isCurrent .stageUnits',
        '.isCurrent .spendSummary','.isCurrent .shopTargets','.isCurrent .upgradeBudget'].every(sel=>{
        const el=q(sel),ok=el&&el.clientWidth>0&&el.scrollWidth<=el.clientWidth+1;
        if(!ok)(check.coachBounds??=[]).push([sel,el?.clientWidth,el?.scrollWidth]);
        return ok;
      });
      const cost=all('.isCurrent .spendSummary span');
      return {fits,icons,width:q('#coachRail').offsetWidth,viewport:innerWidth,
        inset:q('#coachRail').offsetLeft,
        costRow:cost.length===2&&cost[0].offsetTop===cost[1].offsetTop&&
          cost.every(el=>el.querySelector('svg').getBoundingClientRect().width>0&&name(el)===el.dataset.tip),
        center:q('#content').clientWidth};
    };
    check.coachNormal=coachLayout();
    check.rig.detail=q('.isCurrent .ai')?.textContent;
    check.rounds=all('.roundStamp b').map(h=>h.textContent);
    const past=q('.roundGroup:not(.isCurrent)');
    check.recap=!past.open&&past.querySelector('summary').textContent.includes('先留钱');
    past.querySelector('summary').click();
    check.recap=check.recap&&past.open&&!!past.querySelector('.ai').clientHeight;
    past.querySelector('summary').click();
    check.vitals=all('#railVitals span b').map(el=>el.textContent);
    check.shopThumbs=all('.isCurrent .shopTarget img').filter(img=>img.naturalWidth).length;
    check.actionLast=q('.isCurrent').lastElementChild.classList.contains('ai');
    const horizon=q('.isCurrent .turnPlan');
    check.horizon=!!horizon&&horizon.textContent.includes('再下一轮');
    check.spend=all('.isCurrent .spendSummary span').map(el=>[el.textContent,name(el)]);
    check.selectedBudget=q('.isCurrent .shortfall')?.dataset.tip.includes('凯尔后，升 8 级约 24 金，留 50 金还差 26 金');
    check.preferred=q('.isCurrent .recommended')?.dataset.unit;
    sendMock({...real,round:'4-3',economy:{...real.economy,timer:12}});
    check.liveGuide=guideOpen()&&guideName()===kayle.name;
    await snap('timeline');
    q('.isCurrent .shopTarget .heroHit').click();
    check.coachHero=dialog.open&&!!q('.heroProfile');closeHero();
    await snap('glassMatch');
    q('#maxWindow').click();await pause(450);
    check.wideGuideFits=guideOpen()&&q('#guideScroll').scrollWidth<=q('#guideScroll').clientWidth+1;
    check.coachWide=coachLayout();
    await snap('wideGuide');
    q('#maxWindow').click();await pause(450);
    q('#guide .guideSummary button[data-id="4558"]').click();audit();await snap('champion');closeHero();
    const beforeMains={calls:window.__calls,plan:Coach.current(),scroll:q('#railLog').scrollTop};
    guideBack();
    check.shelfIsolated=beforeMains.calls===window.__calls&&beforeMains.plan===Coach.current()&&
      beforeMains.scroll===q('#railLog').scrollTop&&q('#teamShelf').getAttribute('role')==='dialog';
    sendMock({...real,round:'4-3',economy:{...real.economy,timer:11}});
    check.stayList=shelfOpen()&&q('#list').clientWidth>0&&!!q('#matchPanel');
    LiveDesk.hide();
    q('.isCurrent .compare strong').click();
    check.coachGuide=guideOpen()&&tabFits('library')&&guideName()===kayle.name;
    q('nav [data-id=live]').click();

    q('#guide .guideSummary button[data-id="4558"]').click();await snap('championMatch');closeHero();
    const beforeHud=window.__calls,priorPlan=Coach.current(),priorState=state;
    const originalRows=all('.roundGroup').length,priorWidth=innerWidth,priorHeight=innerHeight;
    hudMain.click();
    check.pinLive=live&&hudSynced(false)&&!!q('.isCurrent .ai');
    hudMain.click();await pause(110);
    check.pinLive=check.pinLive&&live&&hudSynced(true)&&state===priorState&&Coach.current()===priorPlan&&
      window.__calls===beforeHud&&all('.roundGroup').length===originalRows&&priorWidth===innerWidth&&priorHeight===innerHeight;
    check.railFonts=['.isCurrent>.ai strong','.isCurrent>.ai p','#railTitle','#railState','#deskSummary b'].every(usesYahei)&&
      getComputedStyle(q('#railTitle')).fontWeight==='600';
    receive({type:'shopDirty',data:''});await pause(45);
    check.pinStale=!q('.isCurrent .ai');
    sendMock({...real,round:'4-3'});await pause(100);
    check.pinResume=!!q('.isCurrent .ai')&&window.__calls===beforeHud&&all('.roundGroup').length===originalRows;
    audit();
    sendMock({...real,round:'4-3',economy:{...real.economy,timer:10}});
    await submit({type:'smokeResize',width:800});await pause(400);
    receive({type:'progress',data:'更新攻略与对局知识库…'});
    check.versionFits=check.versionFits&&versionFits();
    check.creditsGrouped&&=groupedCredits();
    check.creditsFit=['footer','#source','#progress','.dataCredits'].every(sel=>q(sel).scrollWidth<=q(sel).clientWidth+1)
      &&q('#progress').getBoundingClientRect().right<q('.dataCredits').getBoundingClientRect().left;
    receive({type:'progress',data:''});
    check.guideFits=[q('#guide'),q('#guideBar'),q('#guideScroll'),q('.guideSummary'),q('#matchPanel')].every(n=>n.scrollWidth<=n.clientWidth+2);
    check.targetSmall=!!q('#scanTarget').clientWidth&&q('.deskBar').scrollWidth<=q('.deskBar').clientWidth+1;
    await snap('guideSmall');
    q('#guide .guideSummary .heroHit').click();
    check.heroFits=q('#dialog').scrollWidth<=q('#dialog').clientWidth+2;closeHero();
    guideBack();
    check.fits=[q('#coachRail'),q('#content'),q('#list'),q('.card'),q('header')].map(n=>n.scrollWidth<=n.clientWidth+2);
    check.coachNarrow=coachLayout();
    check.narrowCaptions=hasCaption('#scanTarget','识别阵容')&&hasCaption('#start','暂停')&&hasCaption('.assistantBtn','对局工具')&&
      ['header nav','.railHead','.deskBar','#mainActions','#list .card .cta'].every(s=>q(s).scrollWidth<=q(s).clientWidth+1);
    LiveDesk.hide();
    await snap('narrow');
    check.actionFits=q('.isCurrent .ai').getBoundingClientRect().bottom<=q('#railLog').getBoundingClientRect().bottom;
    toggleSettings();
    check.settingsFit=['general','ai','data','help','about'].map(name=>{
      pane(name);
      const current=q('.settingsSide [aria-current="page"]');
      return current?.dataset.pane===name&&!q('#'+current.getAttribute('aria-controls')).hidden&&
        ['.settingsSide','.settingsBody','.settingsSide [aria-current="page"]'].every(s=>q(s).scrollWidth<=q(s).clientWidth+1)&&
        current.querySelector('svg').getBoundingClientRect().width>0&&versionFits();
    });
    await pause(100);
    await exerciseAppUpdate(true);
    pane('general');await snap('preferencesSmall');
    check.smallTooltip=await hover(q('#forgetSamples'));leave(q('#forgetSamples'));
    toggleSettings();
    await submit({type:'smokeResize',width:check.initial[0]});await pause(320);
    receive({type:'shopDirty',data:''});
    check.briefStale=!Coach.overlayPlan();
    check.shopStale=!q('.isCurrent .ai')&&q('#railState').textContent==='商店刷新';
    sendMock({...real,round:'4-3'});
    sendMock({...real,round:'4-3',combat:true});
    check.combatIdle=!q('.isCurrent .ai')&&q('#railState').textContent==='战斗中';
    sendMock({...real,round:'4-3'});
    sendMock({...real,match:false});
    check.heldHistory=q('#railState').textContent==='画面中断'&&all('.roundGroup').length===2&&!q('.isCurrent');
    sendMock({...real,round:'4-3'});
    check.resumed=!!q('.isCurrent .ai')&&all('.roundGroup').length===2;
    // The chosen action must expire on a budget change even if no new review is due.
    const beforeReview=window.__calls;
    const cheaper={...real,round:'4-3',economy:{...real.economy,gold:51}};
    sendMock(cheaper);
    check.localBudget=!q('.isCurrent .ai,.isCurrent .spendSummary')&&q('#railGold').textContent==='51'&&
      q('#railState').textContent==='本地运营'&&all('.roundGroup').length===2&&
      q('.isCurrent .shopTarget .afterBuy')?.textContent.includes('47')&&
      q('.isCurrent .shortfall')?.dataset.tip.includes('还差 27 金');
    sendMock({...cheaper,shop:[...cheaper.shop].reverse()});
    await pause(150);
    check.noExtraReview=window.__calls===beforeReview&&!q('.isCurrent .ai')&&all('.roundGroup').length===2;
    // The same card exists at a different position. A delayed, once-valid
    // mark_shop reply cannot be rebound to that slot, even in the same round.
    {
      const changed={...cheaper,shop:[...cheaper.shop].reverse()},row=q('.roundGroup.isCurrent');
      const previous=replies[1];
      sendMock(changed);sendMock(changed);
      receive({type:'coachProgress',data:{request:previous.request,stage:'purchase',details:{name:'凯尔',cost:4,left:48,interest:4}}});
      receive({type:'coachReply',data:{...previous,text:'拿下凯尔 · 4 金\n过期店位复核'}});
      await pause(90);
      check.m1LateReply=previous.mark?.kind==='shop'&&previous.mark.id==='4558'&&
        changed.shop.indexOf('4558')!==real.shop.indexOf('4558')&&window.__calls===beforeReview&&
        row===q('.roundGroup.isCurrent')&&!q('.isCurrent .ai,.isCurrent .boardCue')&&
        !Coach.overlayPlan()?.mark&&!q('#railLog').textContent.includes('过期店位复核')&&
        q('.isCurrent .shopTarget .afterBuy')?.textContent.includes('47');
    }
    receive({type:'live',data:false});
    check.paused=q('#railState').textContent==='已暂停'&&all('.roundGroup').length===2&&!q('.isCurrent');
    await submit({type:'disableCoach'});await pause(150);
    receive({type:'live',data:true});
    sendMock({...real,round:'1-2'});
    check.newGame=all('.roundGroup').length===1&&q('.roundStamp b').textContent==='1-2'&&!q('.railMessage.ai');
    for(let i=0;i<26;i++)sendMock({...real,round:'2-1',economy:{...real.economy,gold:10+i}});
    check.mergedBudget=all('.roundGroup').length===2&&q('#railGold').textContent==='35';
    for(let i=0;i<26;i++)sendMock({...real,round:(2+Math.floor(i/7))+'-'+(1+i%7),economy:{...real.economy,gold:10+i}});
    check.historyBounded=all('.roundGroup').length===20&&!q('.railMessage.ai')&&
      q('#railLog').lastElementChild.classList.contains('isCurrent')&&q('.roundStamp').title.includes('16 金');
    // Leave the board open so losing the shop row changes the drawer height.
    if(q('#boardDrawer').hidden)q('#boardToggle').click();
    const historyLog=q('#railLog'),reading=historyLog.children[6];
    reading.open=true;
    await pause(90);
    historyLog.scrollTop+=reading.getBoundingClientRect().top-historyLog.getBoundingClientRect().top-25;
    await pause(130);
    const readingTop=reading.getBoundingClientRect().top;
    sendMock({...real,round:'5-6',shop:[],economy:{...real.economy,gold:47}});
    await pause(130);
    check.readingPosition=[readingTop,reading.getBoundingClientRect().top,reading.open,reading.isConnected,q('#railLatest').hidden];
    check.historyHeld=reading.open&&reading.isConnected&&!q('#railLatest').hidden&&
      Math.abs(reading.getBoundingClientRect().top-readingTop)<=2;
    const offset=reading.getBoundingClientRect().top-historyLog.getBoundingClientRect().top;
    const locked=boardNow().lock,hud=q('#hudEnabled').checked;
    q('nav [data-id=library]').click();
    check.tabHistory=tabFits('library');
    q('nav [data-id=review]').click();
    const previousRound=q('.reviewRow b').textContent;
    q('.reviewRow button').click();
    sendMock({...real,round:'5-7',shop:[],economy:{...real.economy,gold:48}});
    await pause(100);
    check.tabHistory&&=tabFits('review')&&live&&boardNow().lock===locked&&q('#hudEnabled').checked===hud;
    check.reviewReading=q('.reviewRow.current b').textContent===previousRound&&q('#reviewTurnTitle').textContent.startsWith(previousRound);
    q('nav [data-id=live]').click();
    await pause(130);
    check.tabHistory&&=tabFits('live')&&reading.isConnected&&reading.open&&!q('#railLatest').hidden&&
      q('#railGold').textContent==='48'&&Math.abs(reading.getBoundingClientRect().top-historyLog.getBoundingClientRect().top-offset)<=2;
    q('#railLatest').click();
    check.jumpBack=historyLog.scrollHeight-historyLog.clientHeight-historyLog.scrollTop<2&&q('#railLatest').hidden;
    q('#boardToggle').click();
    receive({type:'error',data:'等待金铲铲 PC 版启动'});
    check.gameExit=!q('#railEmpty').hidden&&!q('#railLog').childElementCount&&q('#railVitals').hidden;
    sendMock(real);
    receive({type:'live',data:false});
    q('[data-do=clear]').click();
    check.cleared=!q('#railEmpty').hidden&&!q('#railLog').childElementCount&&q('#railProgress').hidden;
    receive({type:'live',data:true});
    sendMock({...real,round:'3-2'});
    check.targetUnpinned=!boardNow().lock&&q('#guideBar small')?.textContent==='推荐';
    const candidates=all('#matchPanel [data-do=playComp]');
    check.matchEnter=candidates.length===3&&!q('#dialog').open&&
      candidates.every((button,j)=>{
        const row=Coach.current().rows[j],card=button.closest('.matchOption');
        return button.getAttribute('aria-label').includes(row.c.name)&&card.scrollWidth<=card.clientWidth+1&&
          (!row.direction||row.required.length||row.exclusive||card.textContent.includes(row.direction));
      })&&
      q('#matchPanel .matchCount progress').max===E.playable(Coach.current().r.c).length&&
      q('#matchPanel .matchShop').getBoundingClientRect().top<q('#matchPanel .matchDirections').getBoundingClientRect().top;
    audit();await snap('matchPick');
    const target=candidates[1].dataset.id;
    candidates[1].click();
    const team=Coach.current().r.c,card=Coach.current().recruits.find(h=>!real.units.includes(h.heroId)&&h.role!=='过渡');
    const shopFrame={...real,round:'3-2',shop:[card.heroId],economy:{...real.economy,gold:42}};
    sendMock(shopFrame);
    check.matchLock=boardNow().lock===target&&team.compId===target&&guideName()===team.name&&
      q('#matchPanel .matchUnit').dataset.unit===card.heroId&&!boardNow().units.includes(card.heroId)&&
      q('.isCurrent').dataset.comp===target&&!q('#matchPanel .matchDirections');
    audit();await snap('match');
    q('#guideBar [data-do=detail]').click();
    check.detailInLibrary=guideOpen()&&tabFits('library')&&guideName()===team.name&&!q('#matchPanel')&&
      q('.guideBuild').clientWidth>0&&boardNow().lock===target&&q('#gameBar').hidden;
    sendMock({...shopFrame,economy:{...shopFrame.economy,gold:43}});
    q('nav [data-id=live]').click();
    check.detailInLibrary&&=!q('.guideBuild')&&!q('.guideColumns')&&q('#matchPanel').clientWidth>0&&
      !q('#gameBar').hidden&&!shelfOpen()&&q('#coachRail').clientWidth>q('#content').clientWidth;
    check.matchReturnLive=tabFits('live')&&guideOpen()&&guideName()===team.name&&boardNow().lock===target&&
      q('#railGold').textContent==='43'&&q('#matchPanel .matchUnit')?.dataset.unit===card.heroId;
    receive({type:'shopDirty',data:''});
    check.matchRefresh=getComputedStyle(q('#matchPanel .matchShop')).display==='none'&&
      getComputedStyle(q('#matchPanel .matchMove:not(.matchShop)')).display==='none';
    sendMock({...shopFrame,choices:['2021','3093','20834']});
    check.matchChoices=all('#matchPanel .matchHex section').length===3&&!!q('.matchHex .preferred')&&
      q('.matchHex section:nth-child(2) b').textContent===db.hex['3093']&&!boardNow().shop.length&&!q('#matchPanel .matchUnit');
    audit();await snap('matchHex');
    q('.matchHex section:nth-child(2) button').click();
    check.matchTaken=boardNow().augments.includes('3093')&&boardNow().lock===target;
    sendMock({...shopFrame,round:'3-3'});
    guideBack();
    sendMock({...shopFrame,round:'3-4'});
    check.matchBrowse=!!q('#matchPanel')&&boardNow().lock===target&&shelfOpen();
    q('#list [data-do=playComp]').click();
    check.matchReturn=!!q('#matchPanel')&&Coach.current().r.c.compId===boardNow().lock;
    // Unlocking from a library detail must not leave the live toolbox blank
    // or freeze the previously selected team when there is no lock anymore.
    q('#guideBar [data-do=detail]').click();
    q('#guideBar [data-coach=lock]').click();
    check.deskUnlock=tabFits('library')&&!boardNow().lock&&guideOpen();
    q('nav [data-id=live]').click();
    check.deskUnlock&&=tabFits('live')&&!boardNow().lock&&q('#matchPanel')?.clientWidth>0&&
      q('#guide').dataset.comp===Coach.current().r.c.compId;
    const byCode=db.comps.find(c=>c.gameCode&&c.compId!==boardNow().lock);
    await Lineup.open('试试 '+byCode.gameCode);
    check.codeLock=guideName()===byCode.name&&boardNow().lock===byCode.compId&&
      Coach.current().context.lock===byCode.compId&&result[0].c===byCode&&!!q('#matchPanel');
    await Lineup.open('【阵容码】##bad');
    check.codeInvalid=q('#lineupApply').disabled&&boardNow().lock===byCode.compId;
    q('#lineupClose').click();
    const outside='【阵容码】#外部#MTIzNDU2Nzg5MDEyMzQ1Njc4OTAxMjM0NTY3ODkw';
    const otherCode='【阵容码】 #外部#'+btoa('9'.repeat(30));
    localStorage.removeItem('buddySharedRosters1');
    await Lineup.open(otherCode+'\n'+outside.replace('】#','】 #').replace('ODkw','ODk\nw'));
    const picker=q('#lineupChoices');
    check.codeBatch=!picker.hidden&&picker.options.length===3&&q('#lineupApply').disabled&&boardNow().lock===byCode.compId;
    picker.selectedIndex=1;picker.dispatchEvent(new Event('change'));
    q('#lineupScan').click();
    picker.selectedIndex=2;picker.dispatchEvent(new Event('change'));
    await pause(300);
    check.codeSwap=q('#lineupCode').value===outside&&!q('#lineupNames').value&&q('#lineupApply').disabled;
    q('#lineupPaste').click();
    for(let i=0;i<80&&q('#lineupPaste').disabled;i++)await pause(50);
    check.codeRejectBoard=!q('#lineupNames').value&&q('#lineupApply').disabled&&boardNow().lock===byCode.compId&&!!q('#lineupInfo').textContent;
    q('#lineupScan').click();
    for(let i=0;i<80&&q('#lineupScan').disabled;i++)await pause(50);
    check.codeScan=q('#lineupNames').value==='凯尔 凯南 纳尔'&&boardNow().lock===byCode.compId&&q('#lineupTitle').textContent==='外部';
    q('#lineupFaces [data-carry="1"]')?.click();
    check.codeCarry=q('#lineupNames').value==='凯南 凯尔 纳尔';
    q('#lineupNames').value='凯尔 凯南 纳尔';
    q('#lineupNames').dispatchEvent(new Event('input'));
    q('#lineupRemember').checked=true;
    audit();await snap('sharedLineup');
    check.codeFits=q('#lineupForm').matches(':popover-open')&&
      q('#lineupForm').scrollWidth<=q('#lineupForm').clientWidth&&q('#lineupFaces img')?.getBoundingClientRect().width>0;
    q('#lineupApply').click();
    for(let i=0;i<30&&boardNow().lock!=='imported';i++)await pause(25);
    check.codeCustom=boardNow().lock==='imported'&&result[0].c.imported&&!!q('#matchPanel')&&
      Coach.current().context.lineup.join(',')==='4558,1554,1551'&&!JSON.stringify(Coach.current().context).includes('MTIzND')&&
      !db.comps.some(c=>c.imported)&&!q('#guideBar [data-do=source]');
    sendMock({...real,round:'1-2'});
    check.matchReset=!Lineup.custom&&!boardNow().lock&&!boardNow().augments.length&&!!q('#matchPanel .matchDirections');
    await Lineup.open(otherCode);
    check.codeSeparate=!boardNow().lock&&!q('#lineupNames').value;
    q('#lineupClose').click();
    await Lineup.open(outside.replace('外部','重命名'));
    check.codeRemember=boardNow().lock==='imported'&&Lineup.remembered&&Coach.current().context.lineup.join(',')==='4558,1554,1551'&&
      !/MTIzND|外部|重命名/.test(localStorage.getItem('buddySharedRosters1'));
    q('#guideBar [data-do=forgetCode]')?.click();
    check.codeForget=!Lineup.remembered&&localStorage.getItem('buddySharedRosters1')==='[]'&&boardNow().lock==='imported';
    q('#guideBar [data-coach=lock]')?.click();
    // Synthetic observations only. Never read the desktop, clipboard or live game here.
    const rosterBackup=RosterFile.season(db.set);
    const rosterText=()=>JSON.stringify(RosterFile.season(db.set).records);
    const putRosters=(rows,imported=RosterFile.season(db.set).imported)=>{
      RosterFile.save(db.set,rows,imported);
      Roster.load();
    };
    const savedRosters=async()=>{
      if(!await RosterFile.flush())throw Error(RosterFile.problem);
    };
    putRosters([],[]);
    const observePage=data=>receive({type:'lineupSaved',data});
    const makePage=(index,ids)=>({set:db.set,version:db.version,title:'星光阵容',ids,portraits:true,
      carry:index===2?ids[0]:null,notes:{'前期过渡':'前期保留两星前排。','装备分析':'优先留攻速装。'},
      stage:{index,population:ids.length,priority:['2010','2013'],slots:ids.map((id,j)=>({id,row:1+Math.floor(j/7),col:1+j%7,stars:j?1:3,items:j?[]:['2010','2013']}))}});
    const earlyPage=makePage(0,['1558','2552','3563','1561']);
    const finalPage=makePage(2,['4564','1558','2552','3563','4560','4569','5560','1561','5564']);
    finalPage.stage.slots.push({id:null,row:3,col:1,stars:4,items:[]});
    const middlePage=makePage(1,['1558','2552','3563','1561','4560','4569','4564']);
    if(!q('#autoArchive').checked)q('#autoArchive').click();
    q('#autoArchive').click();observePage(finalPage);q('#autoArchive').click();
    observePage({...finalPage,set:16});observePage({...finalPage,version:'0'});observePage({...earlyPage,ids:['1','2','3','4']});
    check.rosterReject=Roster.count===0;
    const priorTarget=boardNow().lock;
    observePage(earlyPage);observePage(finalPage);observePage(middlePage);
    const withTasks={...finalPage,notes:{'搜牌节奏':'保留经济升八级。'},tasks:{'5560':'七级后留足金币。'}};
    observePage(withTasks);
    const beforeRepeat=rosterText();
    observePage(withTasks);Roster.load();
    check.rosterSave=beforeRepeat===rosterText()&&Roster.count===1&&boardNow().lock===priorTarget&&
      Roster.search('升八级').length===1&&Roster.search('星光')[0]?.heroes.length===9&&Roster.search('薇恩')[0]?.equips.length===2;
    await savedRosters();
    showTab('library');
    if(Guide.active())guideBack();
    filterLibrary('all');
    const librarySearch=value=>{q('#search').value=value;q('#search').dispatchEvent(new Event('input'));};
    const mixed=()=>all('#list .cards').length===1&&all('#list .card').length===db.comps.length+Roster.count&&
      all('#list .card.rosterRow').length===Roster.count&&all('#list .customTag').length===Roster.count&&
      q('#list .rosterRow .customTag')?.textContent==='自定义'&&!!q('#list .rosterRow .traits')&&
      !q('#list .rosterRow .stat')&&!q('#list .card:not(.rosterRow) [data-do=deleteRoster]');
    check.libraryMerged=libraryTools()&&mixed();
    const pickerLayout=()=>all('#libraryQuery select').map(el=>[el.offsetLeft,el.offsetWidth]).join();
    const pickerBaseline=pickerLayout();
    const supportsPicker=CSS.supports('appearance:base-select')&&CSS.supports('selector(select::picker(select))')&&matchMedia('(forced-colors:none)').matches;
    check.libraryPickers=all('#libraryQuery select').length===2&&all('#libraryQuery select').every(el=>
      name(el)&&el.options.length===6&&(!supportsPicker||getComputedStyle(el).appearance==='base-select'));
    for(const [name,predicate] of [['recommended',c=>!c.archive],['code',c=>!!c.gameCode],['large',c=>c.sampleCount>=50],
      ['other',c=>!c.gameCode],['mine',c=>!!c.archive],['all',()=>true]]){
      filterLibrary(name);
      check.libraryPickers&&=pickerLayout()===pickerBaseline;
      const expected=[...db.comps,...Roster.all()].filter(predicate).map(c=>c.compId).sort();
      check.libraryMerged&&=libraryTools()&&all('#list .card').map(el=>el.dataset.id).sort().join()===expected.join();
    }
    const orderBy=value=>{q('#sort').value=value;q('#sort').dispatchEvent(new Event('change'));};
    orderBy('top4');
    check.libraryPickers&&=pickerLayout()===pickerBaseline;
    orderBy('avg');
    check.libraryMerged&&=q('#list .card:last-child')?.classList.contains('rosterRow')&&mixed();
    filterLibrary('mine');
    check.libraryMerged&&=q('#sort').disabled&&q('#sort').value==='fit';
    filterLibrary('all');
    check.libraryMerged&&=!q('#sort').disabled&&q('#sort').value==='avg';
    orderBy('fit');
    librarySearch('优先留攻速装');
    check.libraryMerged&&=libraryTools()&&all('#list .card').length===1&&!!q('#list .rosterRow');
    librarySearch('没有这套阵容');
    check.libraryMerged&&=libraryTools()&&!q('#list .card')&&!!q('#list .blank');
    librarySearch('');
    check.libraryMerged&&=mixed()&&boardNow().lock===priorTarget;
    for(const [button,tool] of [['openStudio','ai'],['newRoster','h']]){
      q('#'+button).click();
      check.libraryMerged&&=q('#rosterForm').matches(':popover-open')&&q('#rosterTools input:checked')?.value===tool;
      q('#rosterClose').click();
    }
    check.rosterCaptions=!!q('#newRoster [data-art=rosterAdd] image')&&hasCaption('#newRoster','新建阵容')&&hasCaption('.rosterRow [data-do=useRoster]','本局使用')&&
      hasCaption('.rosterRow [data-do=deleteRoster]','删除')&&hasCaption('.rosterRow [data-do=editRoster]','编辑');
    audit();await snap('myRosters');
    {
      // Exercise a real image paste without using the system clipboard. Only
      // this synthetic image may reach the selected loopback test model.
      const before=rosterText(),initialLock=boardNow().lock,liveCalls=window.__calls;
      const fixture=new Promise(resolve=>window.__buddyGuide=resolve);
      await submit({poster:true});
      const bytes=Uint8Array.from(atob(await fixture),ch=>ch.charCodeAt(0));
      delete window.__buddyGuide;
      // Clearing a file input empties its associated FileList in WebView2.
      // Each deliberate selection gets its own list, just like the picker.
      const guideFiles=(count=1)=>{
        const transfer=new DataTransfer();
        for(let i=0;i<count;i++)transfer.items.add(new File([bytes],'board'+i+'.png',{type:'image/png'}));
        return transfer;
      };
      const waitGuide=async fn=>{
        for(let i=0;i<230;i++){if(fn())return;await pause(55);}
        throw Error('攻略图导入超时 · '+q('#posterStatus').textContent);
      };
      check.posterEntry=hasCaption('#openPoster','一图流导入');
      q('#openPoster').click();audit();
      check.posterEntry&&=q('#posterDialog').open&&hasCaption('#posterChoose','选择图片');
      q('#posterClose').click();
      const paste=new ClipboardEvent('paste',{clipboardData:guideFiles(),bubbles:true,cancelable:true});
      q('#openPoster').dispatchEvent(paste);
      await waitGuide(()=>!q('#posterEdit').disabled);
      check.posterLocal=paste.defaultPrevented&&!q('#posterViewLocal').hidden&&
        q('#posterViewAI').hidden&&all('.posterBoard img').length===8&&all('.posterGear img').length===3&&
        q('#posterPreview').textContent.includes('凯尔')&&rosterText()===before&&boardNow().lock===initialLock;
      audit();await snap('posterImport');
      q('#posterZoom').click();q('#posterZoom').click();
      q('#posterCrop').click();
      check.posterSelect=q('#posterEdit').disabled&&q('#posterSave').disabled&&q('#posterAI').disabled&&!q('#posterCropBar').hidden;
      q('#posterCrop').click();
      await submit({type:'smokeResize',width:800});await pause(330);
      const fits=selector=>q(selector).scrollWidth<=q(selector).clientWidth+1;
      check.posterNarrow=libraryTools()&&['#heading','#filters','#posterDialog','#posterWork','#posterPreview','#posterFoot'].every(fits)
        &&hasCaption('#newRoster','新建阵容')&&hasCaption('#openPoster','一图流导入');
      await snap('posterSmall');
      await submit({type:'smokeResize',width:check.initial[0]});await pause(330);
      if(Coach.posterProfile().base!=='http://127.0.0.1:'+window.__port+'/v1/chat/completions')
        throw Error('攻略图测试仅允许回环');
      q('#posterAI').click();
      check.posterConsent=!q('#posterConsent').hidden&&q('#posterModel').textContent.includes('127.0.0.1')&&
        q('#posterEdit').disabled&&q('#posterSave').disabled&&window.__calls===liveCalls&&q('#posterViewAI').hidden;
      q('#posterNo').click();check.posterConsent&&=!q('#posterEdit').disabled&&q('#posterConsent').hidden;
      q('#posterAI').click();
      const several=new ClipboardEvent('paste',{clipboardData:guideFiles(2),bubbles:true,cancelable:true});
      q('#posterNo').dispatchEvent(several);
      check.posterReject=several.defaultPrevented&&q('#posterConsent').hidden&&!q('#posterSave').disabled&&
        q('#posterStatus').textContent.includes('保留上一张')&&all('.posterBoard img').length===8;
      q('#posterAI').click();
      Poster.receive('library',db);
      check.posterSync=q('#posterDialog').open&&q('#posterConsent').hidden&&!q('#posterSave').disabled&&all('.posterBoard img').length===8;
      q('#posterAI').click();q('#posterYes').click();
      await waitGuide(()=>!q('#posterViewAI').hidden);
      audit();
      check.posterAI=all('.posterBoard img').length===3&&all('[data-poster-stage]').length===2&&
        !!q('#posterPreview details')&&window.__calls===liveCalls&&rosterText()===before;
      q('[data-poster-stage="0"]').click();check.posterAI&&=all('.posterBoard img').length===2&&document.activeElement===q('[data-poster-stage="0"]');
      q('#posterViewLocal').click();check.posterAI&&=all('.posterBoard img').length===8;
      q('#posterEdit').click();await pause(90);
      const d=Roster.snapshot();
      check.posterDraft=document.activeElement===q('#rosterTitle')&&q('#rosterForm').matches(':popover-open')&&!q('#posterDialog').open&&
        !q('#posterImage').hasAttribute('src')&&!q('#rosterMain').checked&&q('#rosterApply').hidden&&
        d?.units?.length===8&&d.gear['4558']?.join()==='2016,2038,2010'&&d.boards.slice(0,2).every(b=>!b.slots.length);
      q('#rosterClose').click();await pause(60);
      check.posterDraft&&=before===rosterText()&&initialLock===boardNow().lock&&!Roster.snapshot();
      const file=q('#posterFile');
      filterLibrary('code');
      q('#openPoster').click();
      file.files=guideFiles().files;file.dispatchEvent(new Event('change',{bubbles:true}));
      await waitGuide(()=>!q('#posterSave').disabled);
      q('#posterSave').click();q('#posterSave').click();Poster.receive('library',db);
      await waitGuide(()=>!q('#posterDialog').open);
      await savedRosters();
      const prior=JSON.parse(before),rows=JSON.parse(rosterText()),added=rows.filter(row=>!prior.some(p=>p.id===row.id));
      check.posterSave=q('#libraryFilter').value==='all'&&libraryTools()&&Roster.count===prior.length+1&&all('.rosterRow').length===Roster.count&&
        rows.length===Roster.count&&added.length===1&&added[0].boards[2].slots.length===8&&
        document.activeElement?.dataset.id===added[0].id&&
        added[0].loadouts['4558']?.join()==='2016,2038,2010'&&boardNow().lock===initialLock&&
        !q('#posterImage').hasAttribute('src')&&window.__calls===liveCalls;
      putRosters(prior,[]);await savedRosters();renderList(boardNow(),true);
      q('#openPoster').click();
      file.files=guideFiles().files;file.dispatchEvent(new Event('change',{bubbles:true}));
      await waitGuide(()=>!q('#posterStop').hidden);
      q('#posterClose').click();
      check.posterCancel=!q('#posterDialog').open&&!file.files.length&&!q('#posterImage').hasAttribute('src')&&before===rosterText();
    }
    check.rosterList=libraryTools()&&all('.rosterRow').length===1&&all('.rosterRow .hero').length===9&&
      q('.rosterRow').scrollWidth<=q('.rosterRow').clientWidth;
    const star=()=>q('.rosterRow [data-do=starRoster]');
    star().focus({preventScroll:true});star().click();await savedRosters();await pause(45);
    check.favoriteUI=star().getAttribute('aria-pressed')==='true'&&
      !!star().querySelector('.glyphArt[data-art=star] image[href="icons/star.png"]')&&
      !getComputedStyle(star().querySelector('.glyphArt')).filter.includes('grayscale')&&
      document.activeElement===star()&&(!responds||!!q('.littleStars.gold'));
    star().click();await savedRosters();
    check.favoriteUI&&=star().getAttribute('aria-pressed')==='false';
    q('.rosterRow').click();
    q('#rosterStages [data-phase="2"] [data-id="0"]').click();
    check.rosterGuide=guideOpen()&&q('#guideName').textContent==='星光阵容'&&all('.rosterNote').length===4&&
      all('#rosterStages [data-phase="0"]:not([hidden]) .hex').length===28&&!!q('.rosterTasks')&&!q('#guideBar [data-do=copy]');
    q('#rosterStages [data-phase="0"] [data-id="2"]').click();
    audit();await snap('rosterPanel');

    q('#guideBar [data-do=guideJump]').click();
    await snap('rosterBoard');
    const stageBox=q('#rosterStages [data-phase="2"] .battle').getBoundingClientRect();
    check.rosterBoardFits=all('#rosterStages [data-phase="2"] .hex').every(el=>{
      const b=el.getBoundingClientRect();return b.left>=stageBox.left&&b.right<=stageBox.right;
    })&&q('#rosterStages').scrollWidth<=q('#rosterStages').clientWidth&&
      q('#rosterStages [data-phase="2"] .battle').getBoundingClientRect().top<q('#guideScroll').getBoundingClientRect().bottom;
    q('#guideBar [data-do=guideJump]').click();

    q('#guideBar [data-do=editRoster]').click();
    q('#rosterTitle').value='自用目标';
    q('#rosterFields [data-note="前期过渡"]').value='个人笔记 <b> 原样显示';
    q('#rosterFaces [data-unit="5560"]').click();
    audit();await snap('rosterEdit');
    q('#rosterSave').click();await savedRosters();
    observePage(earlyPage);Roster.load();
    check.rosterEditSaved=q('#guideName').textContent==='自用目标'&&Roster.count===1&&Roster.search('个人笔记').length===1&&
      q('.rosterNote p').textContent.includes('<b>')&&!q('.rosterNote p b')&&!q('#rosterForm').matches(':popover-open');
    q('#guideBar [data-do=useRoster]').click();
    check.rosterTarget=boardNow().lock==='imported'&&Coach.current().context.lineup[0]==='5560'&&
      !/个人笔记|自用目标|星光阵容|原样显示/.test(JSON.stringify(Coach.current().context))&&!q('#guideBar [data-do=copy]')&&!!q('#matchPanel');
    const snapshot=Lineup.custom,sourceId=snapshot.archive.id;
    q('#guideBar [data-do=editRoster]').click();
    q('#rosterFaces [data-drop="1558"]').click();
    q('#rosterPick').click();
    q('#rosterQuery').value=heroes['4558'].name;
    q('#rosterQuery').dispatchEvent(new Event('input'));
    q('#rosterPool [data-choice="4558"]').click();
    const added=q('#rosterPool [data-choice="4558"]').disabled;
    q('#rosterHolder').value='5560';q('#rosterHolder').dispatchEvent(new Event('change'));
    q('#rosterEquip').click();
    q('#rosterPool [data-choice="2010"]').click();
    q('#rosterPool [data-choice="2013"]').click();
    q('#rosterGear [data-unequip="1"]').click();
    const equipped=c=>c.equips.filter(e=>e.heroId==='5560').map(e=>e.equipId).join(',');
    const edited=c=>c.heroes.some(h=>h.heroId==='4558')&&!c.heroes.some(h=>h.heroId==='1558')&&equipped(c)==='2010';
    audit();
    q('#rosterDone').click();
    await snap('rosterLocked');
    const applyReady=!q('#rosterApply').hidden&&!q('#rosterApply').disabled;
    q('#rosterSave').click();await savedRosters();
    observePage(finalPage);Roster.load();
    check.editLocked=added&&applyReady&&Lineup.custom===snapshot&&!equipped(snapshot)&&edited(Roster.find(sourceId))&&
      snapshot.heroes.some(h=>h.heroId==='1558')&&Roster.count===1&&Roster.find(sourceId).archive.stages[2].slots.some(s=>s.id==='1558');
    q('#guideBar [data-do=editRoster]').click();
    const preserved=all('#rosterGear [data-unequip]').length===1&&!!q('#rosterFaces [data-unit="4558"]');
    q('#rosterApply').click();await savedRosters();
    check.applyEdited=preserved&&Lineup.custom!==snapshot&&edited(Lineup.custom)&&boardNow().lock==='imported'&&
      Coach.current().context.lineup.includes('4558')&&!Coach.current().context.lineup.includes('1558')&&
      !JSON.stringify(Coach.current().context).includes('个人笔记')&&Roster.count===1;
    showTab('library');
    if(Guide.active())guideBack();
    filterLibrary('mine');
    q('[data-do=deleteRoster]').click();q('[data-do=deleteRoster]').click();await savedRosters();
    observePage(finalPage);
    check.rosterRemove=Roster.count===0&&boardNow().lock==='imported'&&Lineup.custom.heroes.length===9;
    const customIds=['5564','4569','3566','3558','2556','4554','1551','5565','5567'];
    const gearPage=equip=>({set:db.set,version:db.version,ids:['2551','1562'],stage:{index:1,population:2,slots:[
      {id:'2551',col:1,row:4,stars:1,items:[equip]},{id:'1562',col:2,row:4,stars:1,items:[]}]}});
    const localPlan={pages:[gearPage('2012')],schema:1,set:db.set,version:db.version,id:'mine-regression',title:'置顶阵容',carry:'5564',
      units:customIds.map(id=>[id,heroes[id].name]),notes:{'九羁绊':'测试笔记'},pinned:true,favorite:true};
    Roster.prepare({...localPlan,set:16});Roster.load();
    const rejected=Roster.count===0;
    Roster.prepare([localPlan,localPlan]);Roster.load();Roster.load();render(true);
    check.rosterPin=rejected&&Roster.count===1&&q('.rosterRow.pinned h2')?.textContent==='置顶阵容'&&
      all('.rosterRow .rosterFlag[aria-pressed=true]').length===2&&Coach.current().context.lineup[0]==='5560';
    const revise=(before,id)=>{Roster.prepare({...localPlan,title:'不可覆盖',pages:[gearPage(id)],
      gearFixes:[{index:1,id:'2551',before:[before]}]});Roster.load();};
    revise('2010','2041');
    const saved=()=>Roster.find(localPlan.id)?.archive,opener=()=>saved().stages[1].slots[0].items[0];
    const originalGear=opener()==='2012';
    revise('2012','2013');Roster.load();
    check.rosterGear=originalGear&&opener()==='2013'&&saved().title===localPlan.title&&saved().pinned&&Roster.count===1;
    q('#openStudio').click();
    q('#studioIdea').value='凯尔主 C，前期保血，后期上九';
    await snap('studio');
    const studioDraft={title:'测试构筑',units:['4558','5560'],gear:{'4558':['2010']},keep:false,sources:[],
      notes:{'前期过渡':'先保血','中期运营':'接装后再换','后期运营':'前排先到两星'},
      boards:[
        {index:0,level:2,carry:'1562',slots:[['1550',1,4,1,['2018']],['1562',4,7,2,['2010']]]},
        {index:1,level:5,carry:'1554',slots:[['1550',1,3,2,[]],['1554',3,2,2,['2013']]]},
        {index:2,level:8,carry:'4558',slots:[['5560',1,2,2,[]],['4558',4,1,2,['2010']]]}
      ]};
    const badDraft=structuredClone(studioDraft);
    badDraft.boards[1].slots[1][1]=1;badDraft.boards[1].slots[1][2]=3;
    const initially=JSON.stringify(Roster.snapshot());
    const rejectedDraft=!Roster.applyPlan(badDraft)&&initially===JSON.stringify(Roster.snapshot());
    Roster.applyPlan(studioDraft);
    const fullDraft=Roster.snapshot();
    const studioBoards=studioDraft.boards.every((board,i)=>{
      q('#rosterStageTabs [data-stage-edit="'+i+'"]').click();
      const hero=q('#rosterBoardEditor [data-board-unit="'+board.carry+'"]');
      return hero?.querySelector('.carryMark')&&hero.querySelector('.unitGear img')&&
        Number(q('#rosterLevel').value)===board.level&&Number(q('#rosterCount').textContent)===2&&
        JSON.stringify(board)===JSON.stringify(fullDraft.boards[i]);
    });
    Roster.applyPlan({...badDraft,keep:true,notes:{'中期运营':'先稳前排'}});
    check.studioBoards=rejectedDraft&&studioBoards&&JSON.stringify(Roster.snapshot())===JSON.stringify(fullDraft)&&
      q('#rosterFields [data-note="中期运营"]').value==='先稳前排';
    check.studio=q('#rosterTitle').value==='测试构筑'&&q('#rosterFields [data-note="前期过渡"]').value==='先保血'&&
      Roster.snapshot().gear['4558'][0]==='2010'&&Roster.count===1;
    q('#rosterClose').click();
    q('#newRoster').click();
    {
      const [first,second]=db.heroes.filter(h=>SeasonRules.opposite(db,h.id));
      if(first&&second){
        q('#rosterTitle').value='形态校验';
        const card=id=>q('#rosterPool [data-choice="'+id+'"]');
        card(first.id).click();
        if(q('#rosterCarry').getAttribute('aria-pressed')!=='true')q('#rosterCarry').click();
        q('#rosterStar').click();
        const before=q('#rosterStar').getAttribute('aria-label');
        card(second.id).click();
        const swapped=q('#rosterUnits').value===second.name&&q('#rosterCarry').getAttribute('aria-pressed')==='true'
          &&before===q('#rosterStar').getAttribute('aria-label');
        q('#rosterBoardUndo').click();
        const restored=q('#rosterUnits').value===first.name;
        q('#rosterUnits').value=first.name+' '+second.name;
        q('#rosterUnits').dispatchEvent(new Event('input',{bubbles:true}));
        check.formSwap=swapped&&restored&&q('#rosterSave').disabled&&q('#rosterInfo').textContent.includes('不能同时上场');
        q('#rosterClose').click();q('#newRoster').click();
      }else check.formSwap=!db.heroes.some(h=>h.id==='5550')&&!db.heroes.some(h=>h.id==='5551');
    }
    q('#rosterTitle').value='满盘校验';
    const allCells=db.heroes.slice(0,28);
    q('#rosterUnits').value=allCells.map(h=>h.name).join(' ');
    q('#rosterUnits').dispatchEvent(new Event('input',{bubbles:true}));
    q('#rosterFaces [data-unit]').click();
    const allPlaced=all('#rosterBoardEditor [data-board-unit]').length===28&&q('#rosterCount').textContent==='28';
    q('#rosterSave').click();await savedRosters();Roster.load();render(true);
    const fullSaved=Roster.search('满盘校验')[0];
    check.allBoardCells=allPlaced&&fullSaved.heroes.length===28&&fullSaved.archive.boards[2].population===28;
    const clearFull=()=>q('.rosterRow[data-id="'+fullSaved.compId+'"] [data-do=deleteRoster]').click();
    clearFull();clearFull();await savedRosters();
    q('#newRoster').click();
    q('#rosterTitle').value='临时自选';q('#rosterUnits').value=heroes['4558'].name+' '+heroes['5560'].name;
    q('#rosterUnits').dispatchEvent(new Event('input',{bubbles:true}));
    q('#rosterFaces [data-unit="4558"]').click();
    // Hit-test real hex centres with WebView pointer events, including swaps and item drops.
    const editPhase=i=>q('#rosterStageTabs [data-stage-edit="'+i+'"]').click();
    const hexAt=(row,col)=>q('#rosterBoardEditor [data-row="'+row+'"][data-col="'+col+'"]');
    const onHex=id=>q('#rosterBoardEditor [data-board-unit="'+id+'"]');
    const dragTo=(from,to)=>{
      const point=el=>{
        const {left,top,width,height}=el.getBoundingClientRect();
        return {clientX:left+width/2,clientY:top+height/2};
      };
      from.scrollIntoView({block:'nearest'});
      for(const type of ['pointerdown','pointermove','pointerup'])from.dispatchEvent(new PointerEvent(type,{
        bubbles:true,isPrimary:true,pointerId:22,button:0,...point(type==='pointerdown'?from:to)
      }));
    };
    editPhase(0);
    const emptyStart=all('#rosterBoardEditor [data-row]').length===28&&!onHex('4558');
    dragTo(q('#rosterPool [data-choice="2551"]'),hexAt(4,1));
    dragTo(q('#rosterPool [data-choice="1550"]'),hexAt(1,7));
    dragTo(onHex('2551'),hexAt(1,7));
    const swapped=onHex('2551')===hexAt(1,7)&&onHex('1550')===hexAt(4,1);
    q('#rosterCarry').click();q('#rosterStar').click();q('#rosterEquip').click();
    dragTo(q('#rosterPool [data-choice="2013"]'),onHex('2551'));
    editPhase(1);q('#rosterBoardCopy').click();
    dragTo(onHex('2551'),hexAt(3,3));
    dragTo(onHex('1550'),q('#rosterBoardBench'));
    const removed=!onHex('1550');
    q('#rosterBoardUndo').click();
    q('#rosterBoardClear').click();q('#rosterBoardUndo').click();
    const restored=onHex('2551')===hexAt(3,3)&&onHex('1550')===hexAt(4,1);
    q('#rosterGear [data-unequip]').click();
    editPhase(2);dragTo(onHex('4558'),hexAt(4,7));
    const teamOnly=Roster.snapshot().units.join() === '4558,5560'&&!onHex('2551');
    editPhase(0);audit();q('#rosterSave').click();await savedRosters();Roster.load();render(true);
    const built=Roster.search('临时自选')[0];
    Roster.handle('editRoster',built.compId);
    const lateOnly=onHex('4558')===hexAt(4,7)&&!onHex('2551')&&built.heroes[0].position==='4,7';
    editPhase(0);
    const savedEarly=onHex('2551')===hexAt(1,7)&&onHex('2551').querySelector('.carryMark')&&
      onHex('2551').querySelectorAll('.unitGear img').length===1&&onHex('2551').querySelectorAll('.unitStars svg').length===1;
    editPhase(1);
    check.formationEditor=emptyStart&&swapped&&removed&&restored&&teamOnly&&lateOnly&&!!savedEarly&&
      onHex('2551')===hexAt(3,3)&&!onHex('2551').querySelector('.unitGear img')&&Object.keys(built.archive.stages).length===0;
    q('#rosterClose').click();
    check.rosterCreate=Roster.count===2&&q('.rosterRow h2')?.textContent==='置顶阵容'&&Roster.search('临时自选')[0].archive.carry==='4558';
    q('.rosterRow [data-do=pinRoster]').click();q('.rosterRow [data-do=starRoster]').click();
    Roster.load();render(true);
    check.rosterUnpin=!q('.rosterRow.pinned')&&!q('.rosterFlag[aria-pressed=true]')&&Roster.count===2;
    const removePlan=()=>q('.rosterRow[data-id=mine-regression] [data-do=deleteRoster]').click();
    removePlan();removePlan();await savedRosters();Roster.load();
    check.rosterNoRestore=Roster.count===1&&!Roster.find('mine-regression');
    const disk=await window.__TAURI__.core.invoke('read_rosters');
    const bucket=disk.data.seasons[db.set],record=bucket.records[0];
    check.rosterFile=/^[0-9a-f]{64}$/.test(disk.revision)&&disk.data.schema===1&&
      bucket.records.length===1&&record.id===built.compId&&Object.keys(record.boards).length===3&&
      record.boards[0].slots.some(p=>p.id==='2551'&&p.items[0]==='2013')&&
      record.boards[1].slots.some(p=>p.id==='2551'&&!p.items.length)&&record.boards[2].carry==='4558'&&
      bucket.imported.includes('mine-regression')&&disk.data.seasons[db.set-1].imported[0]==='mine-reload'&&
      localStorage.getItem(rosterKey)==='{'&&!q('#importRosters,#transferRow');
    Roster.prepare(null);putRosters(rosterBackup.records,rosterBackup.imported);
    Roster.load();resetLibrary();showTab('live');Guide.open('imported');
    q('#guideBar [data-coach=lock]')?.click();
    // Arm explicitly, keep the old target until the requested roster is complete.
    const targetBtn=q('#scanTarget');
    const targetPage=(request,record)=>receive({type:'frame',data:{source:'live',
      frame:{match:false,lineupPage:'read',width:2560,height:1440},target:{request,record}}});
    q('#autoArchive').click();
    sendMock({...real,round:'3-2'});
    Coach.select(byCode.compId);
    const baseline=boardNow().units.join(),beforeTarget=rosterText();
    targetBtn.click();
    const oldToken=TargetScan.request;
    check.targetArmed=oldToken>0&&all('[data-do=scanTarget]').every(b=>b.getAttribute('aria-pressed')==='true')&&
      q('#explain').textContent.includes('收藏阵容')&&q('#railState').textContent==='识别阵容';
    targetBtn.click();
    targetPage(oldToken,finalPage);
    targetBtn.click();
    const token=TargetScan.request;
    targetPage(oldToken,finalPage);
    targetPage(token,{...finalPage,set:16});
    targetPage(token,{...finalPage,version:'bad'});
    targetPage(token,earlyPage);
    check.targetWait=token!==oldToken&&boardNow().lock===byCode.compId&&TargetScan.pending&&
      q('#explain').textContent.includes('后期')&&boardNow().units.join()===baseline&&state.held;
    const split=makePage(2,['4569','3566','3558','2556','4554','1551','5565','5567','5564']);
    split.carry=null;
    const aux=['1550','2550','2555','3552','4561','1562','2558','3554'];
    split.stage={index:2,population:17,temporary:aux,slots:[
      ...split.ids.map((id,i)=>({id,row:1+Math.floor(i/3),col:5+i%3,stars:2,items:i>6?['2004','2001']:[]})),
      ...aux.map((id,i)=>({id,row:1+Math.floor(i/3),col:1+i%3,stars:1,items:[]}))]};
    const folded={...split,stage:null,ids:['5564','5567','1551','4554','5565','1550','1562','2550','2555','2556'],folded:true};
    targetPage(token,folded);
    targetPage(token,finalPage);
    targetPage(token,{...split,stage:{...split.stage,population:16}});
    check.targetFold=boardNow().lock===byCode.compId&&TargetScan.pending;
    targetPage(token,split);
    const captured=Lineup.custom;
    check.targetApplied=!TargetScan.pending&&state.held&&boardNow().lock==='imported'&&
      captured?.heroes.length===9&&captured.archive.estimated&&captured.heroes[0].heroId==='5564'&&
      boardNow().units.join()===baseline&&rosterText()===beforeTarget;
    sendMock({...real,round:'3-2',shop:['5564']});
    Timeline.update({stage:'compared',details:{name:byCode.name,count:1}});
    check.targetFollows=result[0].c===captured&&Coach.current().r.c===captured&&
      q('.isCurrent').dataset.comp==='imported'&&q('#guideName')?.textContent===split.title&&
      q('#guideBar small')?.textContent==='已锁定'&&Coach.current().context.lineup.length===9&&
      !Coach.current().context.lineup.some(id=>aux.includes(id))&&!JSON.stringify(Coach.current().context).includes(split.title);
    const ninth='3558',group95=[...aux,ninth],pieces95=group95.map((id,i)=>({name:id,confidence:98,star:1,x:220+i*60,y:i===8?650:400,slot:i===8?0:null}));
    const frame95={...real,round:'3-2',economy:{level:9,gold:30,hp:58},pieces:pieces95,units:group95,shop:[],traits:{},choices:[],missions:[]};
    sendMock(frame95);
    const plan95=Coach.current();
    check.targetQuest=plan95.quest?.value===8&&plan95.quest.step.includes('奎桑提')&&plan95.quest.detail.includes('心之钢')&&
      plan95.context.smeech.join()===group95.join()&&q('.quest95')?.textContent.includes('8/9')&&
      all('.questUnits [data-state="在场"]').length===8&&!plan95.play.move.sale&&!plan95.play.move.best;
    audit();await snap('scanTarget');
    const full95={id:'7552',current:9,total:9,done:false};
    sendMock({...frame95,missions:[full95]});
    check.targetPending=Coach.current().quest?.met&&!Coach.current().quest.ready&&
      Coach.current().quest.line.includes('等结算')&&!Coach.current().recruits.some(x=>x.heroId==='7552');
    sendMock({...frame95,missions:[{...full95,done:true}]});
    check.targetCompleted=Coach.current().quest?.ready&&q('.quest95')?.textContent.includes('已解锁')&&
      !q('.questUnits')&&!Coach.current().recruits.some(x=>aux.includes(x.heroId))&&Coach.current().recruits.some(x=>x.heroId==='7552');
    Coach.reset();
    {
      const draw={...frame95,round:'4-1',units:aux,pieces:pieces95.slice(0,8),shop:['4568','1559','2553']};
      sendMock(draw);Coach.select(kayle.compId);
      const toggle=()=>q('#matchPanel [data-coach=trackSmeech]');
      const before=Coach.current();
      const trackable=before.synergy?.goal==='4558'&&!before.quest&&!!toggle();
      check.traitCompare=!!before.synergy?.others?.some(t=>t.goal==='5557')&&
        q('#guide [data-task="4558"] .taskNext')?.textContent.includes('本局试算')&&
        !!q('.traitGoals [data-trait-goal="5557"]');
      toggle().click();
      const current=Coach.current();
      const drawCue=Coach.overlayPlan();
      check.coachDraw=drawCue.missionId==='7552'&&drawCue.shopHero==='1559'&&drawCue.unlock?.kind==='draw'&&
        drawCue.unlock.buy&&!drawCue.hud?.change&&drawCue.targets.some(t=>t.id==='4568'&&!t.recruit)&&
        drawCue.targets.some(t=>t.id==='2553'&&!t.recruit)&&!('traitCount' in drawCue);
      const compare=()=>q('.traitPlan [data-play=traits]');
      compare().querySelector('summary').click();
      check.traitTrack=trackable&&toggle().getAttribute('aria-pressed')==='true'&&
        current.context.trait_plan?.tracked&&current.context.lock===kayle.compId&&!current.context.smeech&&
        current.quest?.completion==='1559'&&!current.context.deployment&&!current.context.sequence.length&&
        !current.b.units.includes('1559')&&current.context.buyable.includes('1559')&&
        current.synergy.current===8&&q('.traitHead').textContent.includes('手牌最多 8/9')&&
        all('.traitList>span').length===8&&all('.traitOption').length>=3&&
        !!q('.traitOption .heroHit[data-id="2553"]')&&!!q('.isCurrent .traitCue');
      const partner=all('.traitDelta [data-tip]').find(el=>el.dataset.tip.startsWith('安可'));
      check.traitExplain=!!partner&&partner.tabIndex===0&&name(partner).includes('卢锡安')&&
        name(partner).includes('伊泽瑞尔')&&await hover(partner)&&all('.questMeter .lit').length===8&&
        all('.questMeter .possible').length===1;
      if(partner)leave(partner);
      for(let i=0;i<35&&!q('#toast').hidden;i++)await pause(100);
      audit();await snap('traitOptions');
      const lookup=()=>q('#matchPanel [data-play=findTraits]');
      compare().querySelector('summary').click();
      lookup().querySelector('summary').click();await pause(90);
      const star=()=>q('.traitRow[data-lookup="安可"] [data-do=watch][data-id="2553"]');
      const icon2553=q('.traitRow[data-lookup="安可"] [data-do=hero][data-id="2553"]');
      check.traitByName=!!star()&&!!icon2553&&name(icon2553).includes('心之钢')&&
        q('.traitRow[data-lookup="爵士乐"]')?.textContent.includes('升档')&&
        q('.traitRow[data-lookup="安可"]')?.textContent.includes('1 / 2');
      star().focus({preventScroll:true});star().click();
      check.traitWatch=Coach.watching('2553')&&star().getAttribute('aria-pressed')==='true'&&
        Coach.overlayPlan().targets.some(h=>h.id==='2553'&&h.priority&&!h.recruit)&&
        !Coach.current().context.buyable.includes('2553')&&Coach.current().b.lock===kayle.compId;
      audit();await snap('traitLookup');
      star().click();
      check.traitWatch=check.traitWatch&&!Coach.watching('2553')&&lookup().open;
      lookup().querySelector('summary').click();
      compare().querySelector('summary').click();
      compare().querySelector('summary').focus();
      sendMock({...draw,economy:{...draw.economy,gold:0}});
      check.traitBudget=compare().open&&document.activeElement===compare().querySelector('summary')&&
        !Coach.current().r.offer?.budget&&q('.traitOption').textContent.includes('还差 1 金')&&
        !Coach.current().play.transfer;
      check.coachDraw=check.coachDraw&&Coach.overlayPlan().unlock?.buy===false;
      receive({type:'shopDirty',data:''});
      check.traitStale=getComputedStyle(q('.traitPlan')).display==='none'&&!Coach.overlayPlan();
      sendMock({...draw,shop:['4568']});
      check.traitStale=check.traitStale&&compare().open&&Coach.current().quest?.completion==='4568'&&
        !Coach.current().context.buyable.includes('1559')&&!!q('.traitPick.inShop [data-id="4568"]');
      await submit({type:'smokeResize',width:800});await pause(300);
      lookup().querySelector('summary').click();await pause(90);
      check.traitFits=!!q('.lookupPick')&&all('.traitPlan,.traitHead,.traitPicks,.traitDelta,.traitList,.traitPlan summary,.traitGoals,.isCurrent .traitCue,.lookupPicks,.lookupPick')
        .every(el=>el.scrollWidth<=el.clientWidth+2);
      lookup().querySelector('summary').click();
      audit();await snap('traitNarrow');
      await submit({type:'smokeResize',width:check.initial[0]});await pause(320);
      const held={...draw,shop:[],units:aux.concat('4568'),pieces:[...draw.pieces,{...pieces95[8],name:'4568',slot:3}]};
      sendMock(held);
      check.coachHand=Coach.overlayPlan().unlock?.kind==='move'&&!Coach.overlayPlan().shopHero&&
        Coach.overlayPlan().hud.change.slot===4&&Coach.overlayPlan().hud.change.add==='4568';
      check.traitHeld=Coach.current().quest?.transfer?.add==='4568'&&Coach.current().play.transfer.slot===3&&
        Coach.current().context.sequence.length===1&&Coach.current().context.deployment.join()==='4568,'&&
        !!q('.questSteps [data-id="4568"]')&&q('.quest95').textContent.includes('心之钢')&&
        q('.traitPlan .traitPick.inHand')?.textContent.includes('备战席 4')&&compare().open;
      audit();await snap('traitBench');
      sendMock({...held,missions:[{...full95,current:6}]});
      check.traitConflict=!Coach.current().play.transfer&&!Coach.current().quest?.met&&
        !q('.questSteps')&&!q('.traitOption')&&q('.quest95').textContent.includes('任务栏 6/9')&&
        q('.quest95').textContent.includes('棋盘估计 8')&&
        q('.isCurrent').dataset.recap?.split('6/9').length===2&&q('.isCurrent .railTask').textContent.split('6/9').length===2;
      check.coachHand=check.coachHand&&!Coach.overlayPlan().unlock&&!Coach.overlayPlan().hud?.change;
      toggle().click();
      check.traitOff=!Coach.current().quest&&!boardNow().traitFocus&&boardNow().lock===kayle.compId&&
        !q('.questSteps')&&toggle().getAttribute('aria-pressed')==='false';
      const sideUnits=['4568','1553','1562','2558','3554','3552','2555','3566'];
      const sideFrame={...draw,round:'4-2',shop:[],units:sideUnits,pieces:sideUnits.map((name,i)=>({
        name,confidence:98,star:[0,1,7].includes(i)?2:1,x:200+i*60,y:i===7?650:400,slot:i===7?3:null}))};
      sendMock(sideFrame);
      const unchanged=JSON.stringify(Coach.current().context);
      if(compare().open)compare().querySelector('summary').click();
      lookup().querySelector('summary').click();await pause(110);
      const side=q('.lookupList [data-trait-goal="4567"]');
      check.traitNearby=!!side&&side.textContent.includes('备战席 4')&&side.textContent.includes('佛耶戈')&&
        side.textContent.includes('6/6')&&JSON.stringify(Coach.current().context)===unchanged&&
        Coach.current().b.lock===kayle.compId&&!Coach.current().recruits.some(h=>h.heroId==='4567');
      for(let i=0;i<35&&!q('#toast').hidden;i++)await pause(100);
      lookup().scrollIntoView({block:'start'});
      audit();await snap('traitNearbyCard');
      const watchTask=()=>q('[data-coach=trackTrait][data-id="4567"]');
      const originalBuy=Coach.current().context.buyable.join();
      const originalMove=Coach.overlayPlan()?.hud?.change;
      const follow=side?.querySelector('[data-coach=trackTrait]');
      follow?.focus({preventScroll:true});follow?.click();
      const trace=Coach.overlayPlan();
      check.trackOther=!!follow&&watchTask()?.getAttribute('aria-pressed')==='true'&&document.activeElement===watchTask()&&
        Coach.current().synergy.goal==='4567'&&Coach.current().b.lock===kayle.compId&&
        Coach.current().context.buyable.join()===originalBuy&&trace?.missionId==='4567'&&
        trace.step.includes('佛耶戈')&&originalMove?.add==='3566'&&originalMove.slot===4&&
        JSON.stringify(trace.hud?.change)===JSON.stringify(originalMove)&&trace.unlock?.kind==='assist';
      watchTask()?.click();
      check.trackOther=check.trackOther&&!boardNow().traitFocus&&Coach.current().b.lock===kayle.compId&&lookup().open;
      const sideShop={...sideFrame,shop:['3566'],units:sideUnits.slice(0,7),pieces:sideFrame.pieces.slice(0,7)};
      sendMock(sideShop);await pause(100);
      check.traitNearby=check.traitNearby&&lookup().open&&!q('.lookupList [data-trait-goal="4567"]');
      toggle().click();
      const changeFrame=(fieldLast,benchLast,missions=[],shop=[])=>{
        const units=aux.concat(fieldLast,benchLast?[benchLast]:[]);
        return {...draw,round:'4-3',units,missions,shop,pieces:units.map((name,i)=>({name,star:1,confidence:99,
          slot:i===9?3:null,x:i===9?436:220+i*60,y:i===9?650:400}))};
      };
      sendMock(changeFrame('1563',null,[],['4568']));
      // Run the actual UI -> Rig -> loopback model -> overlayPlan pipeline
      // for all four stages, then feed those plans into the native renderer.
      const links=[],reviewed=async()=>{
        const index=check.rig.replies.length+links.length;
        for(let i=0;i<80&&replies.length<=index;i++)await pause(50);
        const r=replies[index];
        if(!r||r.error)throw Error('联动回合 '+index+' · '+(r?.error||q('#railState').textContent));
        await pause(40);
        const plan=Coach.overlayPlan();
        links.push(plan);
        return plan;
      };
      await submit({type:'saveCoach',enabled:true,model:'test',base:'http://127.0.0.1:'+window.__port+'/v1/chat/completions'});
      const linkedShop=await reviewed();
      const drawFull=Coach.overlayPlan();
      const notedOff=q('.isCurrent .boardCue')?.textContent.includes('买后换下')&&!!q('.isCurrent .boardCue [data-id="1563"]');
      sendMock(changeFrame('1563','4568'));
      const firstMove=await reviewed();
      const notedOn=q('.isCurrent .boardCue')?.textContent.includes('备战席 4 · 上场')&&
        q('.benchLine .aiBench:nth-child(4) small')?.textContent==='上场';
      sendMock(changeFrame('4568','1563',[full95]));
      const keep=await reviewed();
      check.coachHold=drawFull.unlock?.buy&&drawFull.shopHero==='4568'&&!drawFull.unlock.board.includes('1563')&&
        firstMove.unlock?.kind==='move'&&firstMove.hud?.change.off==='1563'&&firstMove.hud.change.slot===4&&
        !keep.unlock&&!keep.hud?.change&&keep.brief.next.includes('吉格斯')&&!Coach.current().quest.ready;
      sendMock(changeFrame('4568','1563',[{...full95,done:true}]));
      const back=await reviewed();
      check.coachReturn=back.unlock?.kind==='return'&&back.unlock.original&&back.hud?.change.add==='1563'&&
        back.hud.change.off==='4568'&&back.hud.change.slot===4&&Coach.current().play.immediate.includes('上吉格斯')&&
        Coach.current().context.deployment?.join()==='1563,4568'&&
        Coach.current().context.recovery?.path[0].join()==='4568,1563,1'&&boardNow().lock===kayle.compId;
      check.linkSteps=window.__steps.slice(3);
      check.linkedActions=replies.slice(check.rig.replies.length).map(r=>[r.review.action,r.review.marker||'',r.calls]);
      check.linkedMarks=links.map(p=>p.mark||null);
      check.linkedCues=!!notedOff&&!!notedOn&&linkedShop.hints.length===0&&firstMove.hints.length===0&&back.hints.length===0&&
        q('.isCurrent .boardCue')?.textContent.includes('备战席 4 · 换回')&&
        q('.benchLine .aiBench:nth-child(4) small')?.textContent==='换回'&&
        !!q('.isCurrent .boardCue [data-id="1563"]')&&!!q('.isCurrent .boardCue [data-id="4568"]');
      await submit({linked:links});
      await submit({type:'disableCoach'});await pause(120);
      sendMock(changeFrame('1563','4568'));
      check.coachReturn=check.coachReturn&&!Coach.overlayPlan().unlock&&!Coach.current().quest?.recovery;
      Coach.reset();
      check.traitOff=check.traitOff&&!boardNow().traitFocus;
    }
    const endIds=['5564','5567','5553','3557','3559','4559','5559','2556'];
    const unlockIds=aux.concat('2553');
    const split2={...split,ids:endIds,carry:'5564',stage:{index:2,population:17,temporary:unlockIds,slots:[
      ...endIds.map((id,i)=>({id,row:1+Math.floor(i/2),col:6+i%2,stars:2,items:i===0?['2010','2011','2038']:[]})),
      ...unlockIds.map((id,i)=>({id,row:1+Math.floor(i/4),col:1+i%4,stars:1,items:[]}))]}};
    const wrongMiddle={...split2,ids:[...endIds.slice(0,7),'1551'],stage:{...split2.stage,slots:split2.stage.slots.map(p=>p.id==='2556'?{...p,id:'1551'}:p)}};
    check.strictSplit=!Roster.target(wrongMiddle);
    {
      const id='mine-sea-regression';
      const changes=[['5565','5559'],['5561','3557']],prev=new Map(changes.map(([a,b])=>[b,a]));
      const units=endIds.map(k=>[k,heroes[k].name]);
      putRosters([],[]);
      Roster.prepare({id,schema:1,set:db.set,version:db.version,title:'本机验证',carry:'5564',units,pinned:true,
        pages:[split2],notes:{'换人顺序':'新前排'},finishFix:{changes,beforeNote:'旧前排'}});
      Roster.load();
      const row=JSON.parse(rosterText())[0];
      row.units=[units[0],...units.slice(1).reverse()];
      row.original=endIds.map(k=>prev.get(k)||k).sort().join(',');
      row.notes['换人顺序']='旧前排';
      row.loadouts={'5559':['2011']};
      for(const p of row.stages[2].slots)if(prev.has(p.id)){p.id=prev.get(p.id);p.name=heroes[p.id].name;}
      const save=()=>{putRosters([structuredClone(row)]);return Roster.find(id).archive;};
      const updated=save();
      const migrated=updated.pinned&&updated.notes['换人顺序']==='新前排'&&updated.loadouts['5559'][0]==='2011'&&
        updated.units.map(u=>u[0]).join()===row.units.map(u=>u[0]).join()&&
        updated.stages[2].slots.map(p=>p.id).join()===split2.stage.slots.map(p=>p.id).join();
      Mains.change(id,'toggle');
      const autoPlan=Coach.current();
      check.autoSea=autoPlan.r.c.compId===id&&!boardNow().lock&&autoPlan.quest?.remix&&
        autoPlan.context.lock==='imported'&&autoPlan.context.lineup.length===8&&
        !JSON.stringify(autoPlan.context).includes('本机验证')&&!JSON.stringify(autoPlan.context).includes(id);
      Mains.change(id,'toggle');
      Roster.handle('editRoster',id);
      const onlyFinal=all('#rosterBoardEditor [data-board-unit]').length===8&&split2.stage.temporary.every(k=>!onHex(k));
      dragTo(onHex(endIds[0]),hexAt(1,1));q('#rosterSave').click();await savedRosters();Roster.load();
      const splitSaved=Roster.find(id).archive;
      check.formationSplit=onlyFinal&&splitSaved.boards?.[2].population===8&&
        JSON.stringify(splitSaved.stages)===JSON.stringify(updated.stages)&&splitSaved.stages[2].temporary.length===9;
      row.notes['换人顺序']='我的换人';
      const preserved=save().notes['换人顺序']==='我的换人';
      row.stages[2].slots[0].stars=3;
      const blocked=save().original===row.original;
      putRosters([]);
      check.seaRoster=migrated&&preserved&&blocked&&!Roster.find(id);
      Roster.prepare(null);putRosters(JSON.parse(beforeTarget),rosterBackup.imported);
      await savedRosters();
      localStorage.removeItem(rosterKey);
    }
    sendMock({...frame95,round:'4-4',units:[],pieces:[],missions:[]});
    targetBtn.click();targetPage(TargetScan.request,split2);
    const quickAshe={...frame95,round:'4-4',economy:{level:6,gold:10,hp:65},units:[],pieces:[],shop:['2551'],verifiedShop:['2551']};
    sendMock({...quickAshe,economy:{...quickAshe.economy,levelHeld:true}});
    const heldLevel=q('#railLevel').textContent==='6'&&q('#railLevel').parentElement.title.includes('上次确认');
    sendMock({...quickAshe,shop:[],verifiedShop:[],economy:{...quickAshe.economy,gold:8}});
    check.heldLevel=heldLevel&&q('#railLevel').parentElement.title==='等级';
    const afterAshe=Coach.current();
    check.asheSeen=afterAshe.quest?.remix&&afterAshe.b.tasks['2551'].ready&&!afterAshe.b.units.includes('2551')&&
      !afterAshe.quest.ready&&!/准备解锁|带两件装备/.test(afterAshe.quest.step)&&
      afterAshe.context.readings.some(r=>r.id==='2551'&&r.seen&&r.done);
    const seaField=['2564','1560','1550','2550','2551','1562','2556','3554','5553'];
    const seaUnits=seaField.concat(unlockIds.filter(id=>!seaField.includes(id)));
    const seaFrame={...frame95,round:'4-5',units:seaUnits,pieces:seaUnits.map((name,i)=>({name,confidence:99,star:1,
      slot:i>=9?i-9:null,x:100+i*45,y:400})),shop:[],missions:[]};
    sendMock(seaFrame);
    const seaPlan=Coach.current();
    check.coachPath=Coach.overlayPlan().unlock?.path?.length===3&&
      Coach.overlayPlan().hud?.change?.add===seaPlan.quest.transfer.add;
    const diag=Coach.diagnosticPlan(seaPlan);
    check.logPrivacy=!JSON.stringify(diag).includes(split.title)&&!('rivals' in diag)&&!('context' in diag)&&
      !('items' in diag)&&diag.moves.length===3;
    await submit({diagnostic:{...diag,config:'private_config',key:'private_token'}});
    check.seaPath=!!seaPlan.quest?.remix&&seaPlan.context.lineup.length===8&&
      seaPlan.context.sequence?.length===3&&seaPlan.context.deployment.join()===seaPlan.context.sequence[0].join()&&
      seaPlan.quest.path.at(-1).count>=9&&all('.questSteps .questPair').length===3&&
      !seaPlan.play.move.sale&&!!q('.isCurrent .tactics .changeStep')&&
      !q('.isCurrent .stagePlan')&&!q('#matchPanel .changeStep')&&!q('#matchPanel .matchShop');
    audit();await snap('seaBridge');
    sendMock({...seaFrame,missions:[full95]});
    check.seaHold=!!Coach.current().quest?.met&&!Coach.current().play.transfer&&!q('.questSteps');
    sendMock({...seaFrame,missions:[{...full95,done:true}]});
    check.seaFinish=!!Coach.current().quest?.ready&&!Coach.current().quest.recruit.includes('2553')&&
      Coach.current().quest.display.includes('7552')&&Coach.current().quest.display.length===9;
    const finalUnits=endIds.concat('7552','3554','4568');
    sendMock({...seaFrame,round:'5-5',units:finalUnits,economy:{level:10,gold:26,hp:35},
      pieces:finalUnits.map((name,i)=>({name,confidence:99,star:i===10?2:1,slot:i===10?0:null,x:100+i*45,y:400}))});
    check.seaFlex=Coach.current().quest?.tenth==='4568'&&Coach.current().context.deployment?.join()==='4568,3554'&&
      q('.quest95')?.textContent.includes('舞者')&&all('.questSteps .questPair').length===1;
    targetBtn.click();targetPage(TargetScan.request,withTasks);
    check.targetAgain=Lineup.custom!==captured&&Coach.current().context.lineup[0]==='4564'&&
      !Lineup.custom.archive.estimated&&!TargetScan.pending;
    targetBtn.click();
    const superseded=TargetScan.request;
    Coach.select(byCode.compId);targetPage(superseded,split);
    check.targetOverride=boardNow().lock===byCode.compId&&!TargetScan.pending&&!Lineup.custom;
    targetBtn.click();
    const now=Date.now;
    try{
      Date.now=()=>now()+31000;
      targetPage(TargetScan.request,split);
    }finally{Date.now=now;}
    check.targetTimeout=boardNow().lock===byCode.compId&&!Lineup.custom;
    targetBtn.click();
    targetBtn.click();
    const direct={...folded,folded:false,ids:['5564','5567','1551','4554','5565','2556']};
    targetPage(TargetScan.request,direct);
    check.targetDirect=boardNow().lock==='imported'&&Lineup.custom?.heroes.length===6&&!TargetScan.pending;
    sendMock({...real,round:'3-2'});
    targetBtn.click();
    const interrupted=TargetScan.request;
    receive({type:'live',data:false});receive({type:'live',data:true});
    targetPage(interrupted,split);
    check.targetPaused=!TargetScan.pending&&Lineup.custom?.heroes.length===6;
    sendMock({...real,round:'3-2'});
    q('#guideBar [data-coach=lock]')?.click();
    q('#autoArchive').click();
    const pressure={...real,round:'3-3',units:['2563','2551','2567'],pieces:[],shop:[],shopComplete:true,
      economy:{...real.economy,timer:24}};
    sendMock(pressure);
    Guide.open(kayle.compId);q('#guide [data-coach=lock]').click();
    coach('overview');switchPage('rivals');coach('saveRival');
    check.oneRival=!q('#matchPanel .matchPivot');
    q('[data-coach="rivalSlot"][data-id="1"]').click();coach('saveRival');
    q('[data-do=close]').click();
    const change=q('#matchPanel [data-do=switchComp]'),alt=change?.dataset.id;
    check.matchPivotOffer=!!alt&&boardNow().lock===kayle.compId&&!!q('.isCurrent .swapNote')&&alt!==kayle.compId;
    check.matchPivotOffer&&=hasCaption('#matchPanel [data-do=switchComp]','改用这套')&&
      hasCaption('#matchPanel [data-do=keepTeam]','保持原阵')&&!!q('#matchPanel .matchPivot p')?.textContent;
    audit();await snap('matchPivot');
    sendMock({...pressure,economy:{...pressure.economy,gold:37}});
    Coach.decideTeam(change,true);
    const currentSwitch=q('#matchPanel [data-do=switchComp]');
    check.teamStale=boardNow().lock===kayle.compId&&!!currentSwitch&&change.dataset.token!==currentSwitch.dataset.token;
    currentSwitch.click();
    check.matchSwitch=boardNow().lock===alt&&q('#guide').dataset.comp===alt&&q('.isCurrent').dataset.comp===alt;
    q('#guide [data-coach=lock]').click();
    check.matchUnlock=!boardNow().lock&&!!q('#matchPanel .matchDirections');
    receive({type:'live',data:false});
    check.matchPaused=!q('#matchPanel');
    {
      const units=['4558','5557','4569','4560','3566'];
      const strong={match:true,width:real.width,height:real.height,round:'4-2',units,traits:{},shop:[],shopComplete:true,
        items:['2010'],choices:[],economy:{level:8,timer:25,hp:72,gold:42},
        pieces:units.map((name,i)=>({name,slot:null,star:i?1:2,x:350+90*i,y:400,confidence:97}))};
      const newMatch=()=>{Journal.discard();clearBoard();receive({type:'live',data:true});sendMock(strong);};
      const offerSelector='#matchPanel [data-do=confirmTeam]';
      newMatch();
      check.teamOffered=!boardNow().lock&&q(offerSelector)?.dataset.id===kayle.compId&&
        hasCaption(offerSelector,'本局锁定')&&hasCaption('#matchPanel [data-do=keepTeam]','继续自动')&&
        !!q('#matchPanel .matchPivot p')?.textContent.includes('适合');
      const singleConfirm=!q('#guideBar [data-coach=lock]')?.clientWidth&&hasCaption('#guideBar [data-do=detail]','阵容详情');
      audit();await snap('matchLockOffer');
      q('#matchPanel [data-do=keepTeam]').click();
      sendMock(strong);sendMock({...strong,round:'4-3'});
      check.teamSkip=!boardNow().lock&&!q(offerSelector);
      check.teamSingle=singleConfirm&&hasCaption('#guideBar [data-coach=lock]','本局使用');
      newMatch();
      const expired=q(offerSelector);
      sendMock({...strong,economy:{...strong.economy,timer:7}});
      Coach.decideTeam(expired,true);
      check.teamExpired=!!expired&&!q(offerSelector)&&!boardNow().lock;
      newMatch();
      const pending=q(offerSelector);
      receive({type:'shopDirty',data:''});
      Coach.decideTeam(pending,true);
      sendMock(strong);
      check.teamShopChanged=!!pending&&!boardNow().lock&&pending.dataset.token!==q(offerSelector)?.dataset.token;
      newMatch();
      const beforeFixed=Mains.fixed;
      q(offerSelector).click();
      check.teamChosen=boardNow().lock===kayle.compId&&!q(offerSelector)&&Mains.fixed===beforeFixed;
      Journal.discard();clearBoard();receive({type:'live',data:false});
    }
    // Offline WebView replay. Use actual S19 roster positions and one stable
    // lock. Only a subsequent frame can confirm a merge or allow deployment.
    {
      Journal.discard();clearBoard();receive({type:'live',data:true});
      const mage='5557',target='4569',calls=window.__calls;
      const field=E.playable(kayle).filter(h=>h.heroId!==mage).map(({heroId:name,position})=>{
        const [row,col]=position.split(',').map(Number);
        return {name,star:2,slot:null,confidence:98,x:500+(col-4)*(57+row*2)+(row%2?-14:14),y:252+row*65};
      });
      const bench={name:mage,star:1,slot:3,x:438,y:650,confidence:98};
      const merged=[...field,bench];
      const pair=[...field.map(p=>p.name===target?{...p,star:1}:p),bench,{...bench,name:target,slot:1,x:320}];
      let localSerial=41000;
      const feed=(pieces,gold,shop=[],round='5-2',level=8,hp=round==='5-2'?45:54)=>{
        receive({type:'frame',data:{source:'live',serial:++localSerial,frame:{match:true,width:real.width,height:real.height,round,pieces,units:E.unique(pieces.map(p=>p.name)),
          items:[],traits:{},missions:[],events:[],choices:[],shop,shopComplete:true,
          economy:{level,gold,hp,xp:level===9?[0,80]:round==='5-2'?[64,76]:[68,76],timer:18}}}});
        return Coach.overlayPlan();
      };
      feed(pair,58);Coach.select(kayle.compId);
      const roll=()=>{const p=Coach.overlayPlan()?.hud?.pace;return [p?.kind,p?.id,p?.max,p?.keep];};
      const burst=[roll()];
      const firstOptions=Coach.current().context.plans;
      const pairStory=Coach.overlayPlan().brief;
      const pairText=q('.isCurrent .turnPlan summary')?.textContent||'';
      const compareStory=pairStory.insight?.includes('约里克')&&pairStory.compare.includes('54 金')&&
        pairStory.compare.includes('8 金')&&pairStory.next.includes('如果')&&pairText.includes(pairStory.next);
      receive({type:'shopDirty',data:''});
      const withdrawn=!Coach.overlayPlan();
      feed(pair,56,['2550']);burst.push(roll());
      const draw=['','',target,'',target];
      const offer=feed(pair,54,draw),line=q('.roundGroup.isCurrent');
      feed(pair,54,draw);
      const once=!!line&&q('.roundGroup.isCurrent')===line&&all('.isCurrent .shopTarget').length===1&&
        q('.isCurrent .shopTarget .merge')?.textContent==='2'&&Coach.current().play.tempo.purchase?.left===50&&
        !Coach.current().play.timing.max&&offer?.shopHero===target&&!offer.hud?.pace;
      receive({type:'shopDirty',data:''});
      const cleared=!Coach.overlayPlan();
      const skipped=feed(pair,54,['4550','3559']);
      const noBuy=skipped?.rollStop?.id===target&&skipped.rollStop.keep===54&&!skipped.shopHero&&
        !q('.isCurrent .shopTarget')&&E.mergeStar(boardNow(),target)===2;
      const again=feed(pair,54,[target]);
      const bought=feed(merged,50,[target]);
      const stop=again?.shopHero===target&&!bought?.shopHero&&E.mergeStar(boardNow(),target)===0&&
        !Coach.current().recruits.some(h=>h.heroId===target)&&!q('.isCurrent .shopTarget')&&
        !Coach.current().context.buyable.includes(target)&&!Coach.current().play.timing.max;
      const up=feed(merged,48,[],'6-1');
      const {timing,tempo}=Coach.current().play;
      const preview=timing.level&&tempo.upgrade?.cost===8&&tempo.upgrade.left===40&&
        /7五杀乐队/.test(tempo.fill?.reason)&&up?.hud?.pace?.now&&up.hud.pace.level===9&&
        !up.deployCell&&!up.hud.change&&!Coach.current().context.deployment;
      check.coachOutlook=!!(compareStory&&up.brief.insight?.includes('先空刷')&&
        up.brief.why.includes('7 五杀乐队')&&up.brief.compare.includes('38 金')&&
        up.brief.next.includes('空位')&&!offer?.brief?.insight&&!skipped?.brief?.insight);
      const receipt={token:up.decisionToken,serial:localSerial,round:'6-1',kind:'level',id:mage,level:9,cost:8};
      receive({type:'decisionShown',data:{...receipt,serial:localSerial-1}});
      const staleReceipt=!!Journal.token();
      receive({type:'decisionShown',data:receipt});
      const absent=feed(field,48,[],'6-1');
      const revoke=!absent?.nextFill&&!absent?.deployCell&&!Coach.current().play.timing.level;
      feed(merged,48,[],'6-1');
      const raised=feed(merged,40,[],'6-1',9);
      check.m1Rounds={burst,withdrawn,once,cleared,noBuy,stop,preview,revoke,
        next:up?.nextFill,deploy:raised?.deployCell,
        confirmed:raised?.hud?.change?.add===mage&&!raised.hud.change.off&&!raised.nextFill&&
          Coach.current().context.deployment?.[0]===mage&&Coach.current().b.lock===kayle.compId,
        quiet:window.__calls===calls};
      await pause(20);
      feed([...field,{...bench,slot:null,x:562,y:447}],40,[],'6-1',9);
      sendMock({finished:true,place:2});
      const replay=JSON.parse(localStorage.getItem('buddyRounds2'))[0];
      showTab('review');
      // Earlier checks deliberately left another match selected. The review
      // must preserve that choice until the reader selects the latest result.
      const picker=q('#reviewSelect');
      picker.value='0';picker.dispatchEvent(new Event('change',{bubbles:true}));
      const highlight=q('.reviewDecision');
      check.decisionReplay=!!(staleReceipt&&replay.decision?.shown==='level'&&replay.decision.upgraded&&
        replay.decision.deployed&&replay.decision.estimated&&!replay.decision.activated&&
        !('serial' in replay.decision)&&!('token' in replay.decision)&&
        highlight?.textContent.includes('莫德凯撒')&&highlight.textContent.includes('7 五杀乐队')&&
        highlight.scrollWidth<=highlight.clientWidth+1);
      const issueBefore=localStorage.getItem('buddyRounds2');
      const issueLate=q('.reviewFeedback [data-issue="late"]');
      issueLate?.click();
      const markedGame=JSON.parse(localStorage.getItem('buddyRounds2'))[0];
      const markedLate=issueLate?.getAttribute('aria-pressed')==='true'&&markedGame.feedback==='late';
      issueLate?.click();
      check.decisionReplay&&=!!(markedLate&&issueLate.getAttribute('aria-pressed')==='false'&&
        localStorage.getItem('buddyRounds2')===issueBefore&&q('#reviewSelect').value==='0');
      showTab('live');
      receive({type:'live',data:false});
      // At 13 HP this exact field pair can justify one ordinary interest
      // tier. The previous stop wins even after dropping back below 10 gold.
      clearBoard();receive({type:'live',data:true});
      const hurt=(gold,shop=[])=>feed(pair,gold,shop,'5-2',8,13);
      hurt(12);Coach.select(kayle.compId);
      const urgent=Coach.overlayPlan(),lowBoard=Coach.current().context;
      const lowPath=[roll()];
      hurt(10);lowPath.push(roll());
      hurt(8);lowPath.push(roll());
      const end=hurt(6),natural=hurt(6,[target]);
      check.pairBudget={lowPath,carry:urgent?.hud?.pace?.pairReserve,verified:lowBoard.shop_complete===true,
        seen:lowBoard.timing?.pair_reserve===urgent?.hud?.pace?.pairReserve,
        cost:urgent?.brief.compare.includes('少 1 金利息'),stop:end?.rollStop?.keep,
        buy:natural?.shopHero,revoked:!natural?.hud?.pace&&!natural?.brief?.insight};
      Journal.discard();receive({type:'live',data:false});
      // Run the 5-2 example through the complete WebView -> Rig -> WebView
      // path. A shorter model-approved roll must raise the stop everywhere.
      clearBoard();receive({type:'live',data:true});
      feed(pair,58);Coach.select(kayle.compId);
      const count=replies.length;
      const menu=Coach.current().context.plans;
      await submit({type:'saveCoach',enabled:true,model:'test',base:'http://127.0.0.1:'+window.__port+'/v1/chat/completions'});
      for(let i=0;i<80&&replies.length===count;i++)await pause(50);
      const reply=replies[count];
      const reduced=roll();
      const afterAnswer=Coach.current();
      const layer=Coach.overlayPlan();
      const revised=!layer?.mark&&!layer?.deployCell&&!layer?.nextFill&&
        afterAnswer.play.tempo.roll?.keep===56&&afterAnswer.play.timing.max===1&&
        layer.brief.next.includes('56 金')&&layer.brief.compare.includes('6 金')&&
        q('.isCurrent .rollKeep')?.textContent==='56';
      receive({type:'shopDirty',data:''});
      const silent=!Coach.overlayPlan();
      const stopAfter=feed(pair,56,['2550']);
      await pause(100);
      check.planReview={menu:menu?.chosen,first:firstOptions?.chosen,reduced,revised,silent,
        stopped:stopAfter?.rollStop?.keep===56&&!Coach.current().play.timing.max,
        action:reply?.review?.action,error:reply?.error,calls:reply?.calls,
        compared:reply?.tools?.includes('compare_plans'),steps:window.__steps.slice(calls)};
      await submit({type:'disableCoach'});await pause(120);
      receive({type:'live',data:false});
    }
    {
      // Their original slots, not the index in a compressed list, must reach
      // both the timeline and the targets sent to the native window.
      const start=window.__calls;
      const sample=async(frame,kind)=>{
        clearBoard();receive({type:'live',data:true});
        sendMock(frame);
        if(kind==='bench')Coach.select(kayle.compId);
        const index=replies.length;
        const options=Playbook.boardMarks(db,Coach.current());
        await submit({type:'saveCoach',enabled:true,model:'test',base:'http://127.0.0.1:'+window.__port+'/v1/chat/completions'});
        for(let i=0;i<80&&replies.length===index;i++)await pause(50);
        const reply=replies[index];
        await pause(60);
        const layer=Coach.overlayPlan();
        const result={mark:layer?.mark,request:!!reply?.request&&layer?.markRequest===reply.request,
          tools:reply?.tools,summary:reply?.review?.action,replyCount:replies.length-index,
          candidate:options.some(m=>m.kind===kind),tool:reply?.tools?.includes('mark_'+kind),
          outcome:reply?.review?.marker,calls:reply?.calls,error:reply?.error,
          line:q('.isCurrent .boardCue')?.textContent,phase:q('#railState')?.textContent};
        await submit({type:'disableCoach'});await pause(100);
        receive({type:'live',data:false});
        return result;
      };
      const choice=await sample({...real,round:'3-2',units:[],traits:{},economy:{timer:24},shop:[],pieces:[],
        items:[],choices:['30655','','30665']},'augment');
      const held=['4558','4569','4560','3566','3563','2557','1558'];
      const bench=await sample({...real,round:'4-1',units:held,traits:{},economy:{level:6,gold:13,hp:74,xp:[2,20],timer:8},
        shop:[],items:[],choices:[],pieces:held.map((name,i)=>({name,star:i===6?1:2,confidence:99,
          slot:i===6?2:null,x:i===6?378:300+i*70,y:i===6?645:410}))},'bench');
      check.markerTools={choice,bench,clean:window.__clean,steps:window.__steps.slice(start)};
    }
    Journal.clear();
    clearBoard();receive({type:'live',data:true});
    const deployed=E.playable(kayle).slice(0,4).map(u=>u.heroId);
    const localGame={...real,round:'4-1',economy:{...real.economy,gold:62,level:7},units:deployed,items:kayle.equips.slice(0,2).map(v=>v.equipId),
      pieces:deployed.map((name,i)=>({name,star:i?1:2,confidence:98,x:340+80*i,y:i===3?650:385,slot:i===3?1:null}))};
    sendMock(localGame);
    Coach.select(kayle.compId);
    check.readOnlyHints=!!q('.liveGrid')&&!!q('.chaseLine')&&!!q('.benchLine')&&!!q('.gearStep')&&!!q('[data-play=odds]');
    const oddsPanel=q('[data-play=odds]');
    oddsPanel.open=true;
    check.budgetSimulation=oddsPanel.textContent.includes('预算内搜齐约')&&oddsPanel.textContent.includes('2,048');
    audit();await snap('decisions');
    const onField=['4558','5557','4560','3566','3563','2557','1551','1554'];
    const tactics={...localGame,traits:{},items:['1002','1003','2028'],shop:[],units:[...onField,'4569'],
      economy:{level:8,gold:62,hp:77,xp:[24,48]},
      pieces:[...onField.map((name,i)=>({name,slot:null,star:1,x:220+80*i,y:425,confidence:98})),
        {name:'4569',slot:1,star:1,x:350,y:662,confidence:98},{name:'4558',slot:3,star:1,x:480,y:662,confidence:98}]};
    sendMock(tactics);
    const checkedSteps=sel=>all(sel+' .tactics .planFace').map(el=>el.dataset.id).join();
    const flow=q('.isCurrent .tactics');
    check.tacticFaces=checkedSteps('.isCurrent')==='1554,4569,4558,4569'&&checkedSteps('#matchPanel')===checkedSteps('.isCurrent')&&
      flow.querySelector('.benchSlot')?.textContent==='2'&&flow.querySelector('.gearStep:last-child .railStat')?.textContent==='上场后';
    check.tacticBudget=q('.isCurrent .rollStep .planFace')?.dataset.id==='4558'&&
      q('.isCurrent .rollStep')?.textContent.includes('最多 D 4 次')&&q('.isCurrent .rollKeep')?.textContent==='54';
    const tactical=Coach.current();
    const nativePlan=Playbook.hudPlan(db,tactical);
    const roles=tactical.context.adapt;
    check.liveRoute=roles.front==='4569'&&roles.support==='5557'&&roles.seek==='4558'&&roles.gear.includes('2010')&&
      q('.isCurrent .turnAdjustment')?.textContent.includes('鬼索')&&q('#compRoute')?.textContent.includes('54 金停');
    check.nativePlan=nativePlan?.change?.add==='4569'&&nativePlan.change.off==='1554'&&nativePlan.change.slot===2&&
      nativePlan.gear.map(g=>g.item+'-'+g.to+'-'+g.mode).join()==='2028-4569-after'&&
      !Playbook.boardMarks(db,tactical).some(m=>m.kind==='equip'&&m.item==='2010')&&
      nativePlan.pace?.id==='4558'&&nativePlan.pace.max===4&&nativePlan.pace.keep===54;
    check.strategyMatch=tactical.context.strategies.includes('roll')&&tactical.context.strategies.includes('deploy')&&
      q('.isCurrent .turnRules')?.textContent.includes('停手线');
    check.tacticItems=q('.isCurrent .gearStep .railStat')?.textContent==='先合成'&&
      all('.isCurrent .gearStep .itemIcon').map(el=>el.dataset.id).join()==='1002,1003,2010,2028';
    const partIcon=q('.isCurrent .itemIcon');
    // Let auto-follow finish before the pointer enters the visible item.
    await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
    partIcon?.scrollIntoView({block:'nearest'});
    await pause(80);
    check.tacticHint=!!partIcon&&await hover(partIcon);
    if(partIcon)leave(partIcon);
    check.tacticDetails=q('.isCurrent .turnPlan').textContent.includes('下凯南，上约里克')&&
      q('.isCurrent .turnPlan').textContent.includes('鬼索的狂暴之刃 · 给凯尔');
    await document.fonts.ready;
    check.tacticFonts=usesYahei('#matchPanel')&&usesYahei('#generalTitle');
    check.tacticFits=all('.tactics,.rollStep,.gearStep,.changeStep').every(el=>el.scrollWidth<=el.clientWidth+1);
    audit();await snap('tactics');
    sendMock({...tactics,items:['2010','2028']});
    const finishedKit=Playbook.hudPlan(db,Coach.current());
    check.nativePlan=check.nativePlan&&finishedKit?.gear.map(g=>g.item+'-'+g.to+'-'+g.mode).join()==='2010-4558-give,2028-4569-after';
    check.tacticItems=check.tacticItems&&q('.isCurrent .gearStep .railStat')?.textContent==='直接给'&&
      all('.isCurrent .gearStep .itemIcon').map(el=>el.dataset.id).join()==='2010,2028';
    sendMock({...tactics,pieces:tactics.pieces.map(p=>p.name==='1554'?{...p,confidence:55}:p)});
    check.suppressSwap=!q('.isCurrent .outgoing')&&!q('#matchPanel .outgoing')&&!Coach.current().context.deployment;
    sendMock(localGame);
    sendMock({...localGame,round:'4-2',choices:['2021','3093','20834']});
    sendMock({...localGame,round:'4-2',picked:['3093']});
    check.autoPick=boardNow().augments.includes('3093')&&boardNow().augments.length===1;
    const sighting={...pressure,round:'4-2',scout:true,pieces:pressure.units.map((name,i)=>({
      name,slot:null,star:1,x:300+60*i,y:380,confidence:98}))};
    sendMock(sighting);sendMock(sighting);
    check.autoScout=!boardNow().rivals.some(Boolean)&&boardNow().units.join()===deployed.join()&&state.held;
    sendMock({...sighting,round:'4-1'});
    check.scoutOrder=!boardNow().rivals.some(Boolean);
    sendMock({...localGame,round:'4-3',economy:{...real.economy,hp:55}});
    check.scoutOrder=check.scoutOrder&&!Coach.current().context.scouts.length&&
      Coach.current().competition.includes('4-2 看到')&&Coach.current().competition.includes('还不能确认是哪一家');
    sendMock({...localGame,round:'4-3',items:['1002']});
    sendMock({width:2560,height:1440,match:false,draft:true,round:'4-4'});
    check.draftMode=!!q('.draftView')&&!q('.matchShop')&&boardNow().units.join()===deployed.join()&&
      q('.draftView .needItem')?.textContent.includes('可合 鬼索')&&Coach.overlayPlan()?.brief?.why.includes('鬼索')&&
      !Playbook.boardMarks(db,Coach.current()).length;
    await snap('carousel');
    sendMock({...localGame,round:'4-5'});
    q('nav [data-id=library]').click();
    if(Guide.active())guideBack();
    q('#search').value='';filterLibrary('all');
    q('article [data-do=detail]').click();
    const libraryTeam=guideName();
    q('#guideScroll').scrollTop=190;
    const guidePosition=q('#guideScroll').scrollTop;
    sendMock({finished:true,place:3,match:false});
    check.librarySettlement=tabFits('library')&&guideOpen()&&guideName()===libraryTeam&&guidePosition>0&&
      q('#guideScroll').scrollTop===guidePosition&&!boardNow().lock;
    q('nav [data-id="review"]').click();
    check.summaries=!q('#review').hidden&&all('.reviewRow').length===4&&q('#reviewSelect').textContent.includes('第 3 名')&&!!q('.recordStats');
    check.reviewFull=tabFits('review');
    const selectedTurn=all('.reviewRow')[1],turnText=selectedTurn.querySelector('b').textContent;
    const rect=selectedTurn.getBoundingClientRect();
    const hit=document.elementFromPoint(rect.left+24,rect.top+rect.height/2)?.closest('button');
    check.reviewControls=hit===selectedTurn.querySelector('button');
    selectedTurn.querySelector('button').click();
    const reviewSelected=()=>q('#reviewTurnTitle').textContent.startsWith(turnText)&&q('.reviewRow.current b').textContent===turnText;
    const reviewSideBySide=()=>q('.reviewTurns').getBoundingClientRect().right<=q('.reviewDetail').getBoundingClientRect().left;
    check.reviewLayout=reviewSelected()&&(q('#content').clientWidth<950||reviewSideBySide());
    audit();await snap('review');
    toggleSettings();pane('ai');q('#knowledgePane input[value=memory]').click();
    check.learnedTeam=Journal.memories(0).some(r=>r.id===kayle.compId&&r.places.includes(3))&&q('#learnedCards').textContent.includes(kayle.name);
    toggleSettings();
    await submit({type:'smokeResize',width:800});await pause(320);
    check.reviewLayout&&=reviewSelected()&&tabFits('review')&&q('#review').scrollWidth<=q('#review').clientWidth+1&&
      q('.reviewDetail').getBoundingClientRect().bottom<=q('.reviewTurns').getBoundingClientRect().top;
    const stepReview=dir=>q('.reviewSteps [data-step='+dir+']');
    stepReview('next').click();
    check.reviewControls&&=stepReview('next').disabled&&q('.reviewRow.current')===q('.reviewRow')&&
      hasCaption('.reviewSteps [data-step=prev]','上一条')&&hasCaption('.reviewSteps [data-step=next]','下一条');
    stepReview('prev').click();
    check.reviewControls&&=reviewSelected()&&!q('.reviewNotes')?.textContent.includes('单轮掉血较多');
    audit();await snap('reviewSmall');
    {
      const rankEdit=()=>q('#review [data-do=reviewRank]');
      const changeRank=n=>{
        rankEdit().click();
        const form=q('#reviewRankForm');
        const fits=form&&form.scrollWidth<=form.clientWidth+1&&form.querySelectorAll('.rankGrid input').length===8;
        form.querySelector('input[value="'+n+'"]').click();
        form.querySelector('button[type=submit]').click();
        return fits&&!q('#dialog').open&&reviewSelected();
      };
      rankEdit().click();
      q('#reviewRankForm input[value="7"]').click();
      q('#reviewRankForm [data-do="close"]').click();
      check.reviewRank=Journal.selected()?.place===3&&!q('#dialog').open&&changeRank('unknown')&&
        Journal.selected()?.place===null&&hasCaption('#review .rankEdit','补录名次')&&
        changeRank(1)&&Journal.selected()?.place===1&&Journal.selected()?.placeSource==='manual'&&
        q('#reviewSelect').textContent.includes('第 1 名')&&hasCaption('#review .rankEdit','更正名次')&&
        changeRank(3)&&Journal.selected()?.place===3;
    }
    q('nav [data-id=library]').click();
    if(Guide.active())guideBack();
    filterLibrary('all');
    check.libraryFull&&=tabFits('library')&&libraryTools()&&q('#list').scrollWidth<=q('#list').clientWidth+1;
    audit();await snap('librarySmall');
    check.captionControls&&=captionControls();
    check.libraryPickers&&=Math.abs(q('#libraryQuery').getBoundingClientRect().top-q('#filters').getBoundingClientRect().top)<2;
    check.libraryFull&&=libraryTools(true);
    q('nav [data-id=review]').click();
    check.reviewLayout&&=reviewSelected();
    await submit({type:'smokeResize',width:check.initial[0]});await pause(320);
    q('.reviewRow button').click();
    q('[data-do=clearReview]').click();q('[data-do=clearReview]').click();
    check.purge=!q('.reviewRow')&&!q('.recordStats')&&!Journal.memories(0).length;
    receive({type:'live',data:false});
    await submit({type:'resetCoach'});await pause(140);
    check.board.frame.pieces=real.pieces.map(({x,y,name,star,slot})=>({x,y,name,star,slot}));
  }catch(e){check.error=String(e)+' '+e.stack;}
  await submit({finish:check});
})();
