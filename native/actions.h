- (void)populate:(NSMenu *)menu entries:(NSArray *)entries {
    [menu removeAllItems];
    for (NSArray *entry in entries) {
        NSString *title=entry[0]; id cmd=entry[1];
        if ([title isEqual:@"-"]) {[menu addItem:NSMenuItem.separatorItem];continue;}
        NSMenuItem *item=[menu addItemWithTitle:title action:@selector(menuAction:) keyEquivalent:@""];
        if ([cmd isKindOfClass:NSArray.class]) {
            item.submenu=[[NSMenu alloc] initWithTitle:title]; [self populate:item.submenu entries:cmd];
        } else if ([cmd length]) {
            item.target=self; item.representedObject=cmd;
            if (entry.count>2&&[entry[2] boolValue]) item.state=NSControlStateValueOn;
        } else item.action=NULL;
    }
}
- (void)menuAction:(NSMenuItem *)item {[self handle:item.representedObject];}
- (void)menuNeedsUpdate:(NSMenu *)menu {if (_ready) [self populate:menu entries:E(_pane,@"menu",menu.identifier)];}
// Measure real presentations inside AppKit's tracking/modal loop in isolated UI tests.
- (void)probePopup:(NSString *)name dismiss:(void (^)(void))dismiss {
    if (!getenv("XPLAYER_DATA") || !getenv("XPLAYER_SMOKE_DIR") || !getenv("XPLAYER_TEST_POPUPS")) return;
    NSUInteger start=_movie.frames;
    NSTimer *timer=[NSTimer timerWithTimeInterval:0.85 repeats:NO block:^(NSTimer *timer) {
        fprintf(stderr,"popup %s %lu\n",name.UTF8String,(unsigned long)(self->_movie.frames-start));
        dismiss();
    }];
    for (NSRunLoopMode mode in @[NSEventTrackingRunLoopMode,NSModalPanelRunLoopMode,NSDefaultRunLoopMode])
        [NSRunLoop.mainRunLoop addTimer:timer forMode:mode];
}
- (void)popup:(NSString *)group {
    NSMenu *menu=[NSMenu new]; [self populate:menu entries:E(_pane,@"menu",group)];
    [self probePopup:group dismiss:^{[menu cancelTracking];}];
    [menu popUpMenuPositioningItem:nil atLocation:[_root convertPoint:_window.mouseLocationOutsideOfEventStream fromView:nil] inView:_root];
}
- (void)makeMenus {
    NSMenu *bar=[NSMenu new]; NSApp.mainMenu=bar;
    for (NSArray *pair in @[@[@"Xplayer",@"app"],@[@"文件",@"file"],@[@"编辑",@"edit"],@[@"播放",@"playback"],@[@"视频",@"video"],@[@"音频",@"audio"],@[@"字幕",@"sub"],@[@"窗口",@"window"]]) {
        NSMenu *menu=[[NSMenu alloc] initWithTitle:pair[0]];
        [bar addItemWithTitle:pair[0] action:NULL keyEquivalent:@""].submenu=menu;
        menu.identifier=pair[1];
        if ([pair[1] isEqual:@"app"]) {
            [menu addItemWithTitle:@"关于 Xplayer" action:@selector(orderFrontStandardAboutPanel:) keyEquivalent:@""];
            NSMenuItem *prefs=[menu addItemWithTitle:@"偏好设置…" action:@selector(menuAction:) keyEquivalent:@","];
            prefs.target=self; prefs.representedObject=@"ui:menu:prefs";
            [menu addItem:NSMenuItem.separatorItem];
            [menu addItemWithTitle:@"隐藏 Xplayer" action:@selector(hide:) keyEquivalent:@"h"];
            [menu addItemWithTitle:@"退出 Xplayer" action:@selector(terminate:) keyEquivalent:@"q"];
        } else if ([pair[1] isEqual:@"edit"]) {
            [menu addItemWithTitle:@"剪切" action:@selector(cut:) keyEquivalent:@"x"];
            [menu addItemWithTitle:@"复制" action:@selector(copy:) keyEquivalent:@"c"];
            [menu addItemWithTitle:@"粘贴" action:@selector(paste:) keyEquivalent:@"v"];
            [menu addItemWithTitle:@"全选" action:@selector(selectAll:) keyEquivalent:@"a"];
            [menu addItem:NSMenuItem.separatorItem];
            [menu addItemWithTitle:@"关闭窗口" action:@selector(performClose:) keyEquivalent:@"w"];
            [menu addItemWithTitle:@"最小化" action:@selector(performMiniaturize:) keyEquivalent:@"m"];
        } else menu.delegate=self;
    }
}
- (NSString *)prompt:(NSString *)name initial:(NSString *)value {
    NSAlert *dialog=[NSAlert new]; dialog.messageText=name;
    [dialog addButtonWithTitle:@"确定"]; [dialog addButtonWithTitle:@"取消"];
    NSTextField *field=[[NSTextField alloc] initWithFrame:NSMakeRect(0,0,360,26)];
    field.stringValue=value?:@"";
    dialog.accessoryView=field; dialog.window.initialFirstResponder=field;
    return [dialog runModal]==NSAlertFirstButtonReturn?field.stringValue:nil;
}
- (void)adjustSetting:(NSSlider *)slider {E(_pane,slider.identifier,@(round(slider.doubleValue)).stringValue);}
- (void)showPanel:(BOOL)eq {
    [_adjust close];
    NSDictionary *settings=E(_pane,@"settings",nil);
    NSArray *names=eq?@[@"31 Hz",@"62 Hz",@"125 Hz",@"250 Hz",@"500 Hz",@"1 kHz",@"2 kHz",@"4 kHz",@"8 kHz",@"16 kHz"]:@[@"亮度",@"对比度",@"饱和度",@"色相",@"伽马"];
    NSArray *keys=@[@"brightness",@"contrast",@"saturation",@"hue",@"gamma"];
    CGFloat h=40*names.count+65;
    _adjust=[[NSPanel alloc] initWithContentRect:NSMakeRect(0,0,335,h) styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskUtilityWindow backing:NSBackingStoreBuffered defer:NO];
    _adjust.title=eq?@"十段均衡器":@"画面调节"; _adjust.floatingPanel=YES;
    _adjust.collectionBehavior=NSWindowCollectionBehaviorFullScreenAuxiliary;
    Canvas *pane=[Canvas new]; _adjust.contentView=pane;
    for (int i=0;i<(int)names.count;i++) {
        NSString *key=eq?[NSString stringWithFormat:@"eq:%d",i]:[@"prop:" stringByAppendingString:keys[i]];
        double value=eq?[settings[@"eq"][i] doubleValue]:[settings[keys[i]] doubleValue],limit=eq?12:100;
        NSSlider *s=[NSSlider sliderWithValue:value minValue:-limit maxValue:limit target:self action:@selector(adjustSetting:)];
        s.identifier=key; s.trackFillColor=accent(); [pane addSubview:s];
        place(label(pane,names[i],13,0xffffff,NO),18,i*40+16,63,22); place(s,84,i*40+13,228,25);
    }
    NSButton *reset=[NSButton buttonWithTitle:@"重置" target:self action:@selector(resetPanel:)];
    reset.tag=eq; [pane addSubview:reset]; place(reset,235,h-48,80,30);
    [_adjust center]; [_adjust makeKeyAndOrderFront:nil];
}
- (void)resetPanel:(NSButton *)b {
    E(_pane,b.tag?@"eq":@"reset-color",nil);
    for (NSView *v in _adjust.contentView.subviews) if ([v isKindOfClass:NSSlider.class]) [(NSSlider *)v setDoubleValue:0];
}
- (void)openDialog:(NSString *)tag {
    NSOpenPanel *panel=NSOpenPanel.openPanel;
    panel.canChooseDirectories=[@[@"directory",@"disc",@"capture",@"append"] containsObject:tag];
    panel.canChooseFiles=!panel.canChooseDirectories||[tag isEqual:@"append"];
    panel.allowsMultipleSelection=[@[@"open",@"panes",@"append",@"directory"] containsObject:tag];
    panel.canCreateDirectories=[tag isEqual:@"capture"];
    [self probePopup:tag dismiss:^{[panel cancel:nil];}];
    if ([panel runModal]!=NSModalResponseOK) return;
    NSString *path=panel.URL.path;
    if ([tag isEqual:@"panes"]) E(_pane,@"add-panes",json([panel.URLs valueForKey:@"path"]));
    else if ([tag isEqual:@"capture"]) E(_pane,@"setting:capture",path);
    else if ([tag isEqual:@"disc"]) {
        BOOL bd=[NSFileManager.defaultManager fileExistsAtPath:[path stringByAppendingPathComponent:@"BDMV"]];
        E(_pane,@"url",[NSString stringWithFormat:@"%@:///%@",bd?@"bd":@"dvd",path]);
    } else if ([tag isEqual:@"audio"]||[tag isEqual:@"subtitle"]) E(_pane,tag,path);
    else E(_pane,[tag isEqual:@"append"]?tag:@"open",json([panel.URLs valueForKey:@"path"]));
}

- (void)handle:(NSString *)cmd { E(_pane,@"post",cmd); }
- (void)present:(NSString *)cmd {
    if (!_ready || !_window) return;
    NSString *tag=[cmd substringFromIndex:3];
    if ([tag hasPrefix:@"menu:"]) [self popup:[tag substringFromIndex:5]];
    else if ([@[@"open",@"panes",@"append",@"directory",@"disc",@"capture",@"subtitle",@"audio"] containsObject:tag]) [self openDialog:tag];
    else if ([tag isEqual:@"list-purge"]) {
        NSAlert *alert=[NSAlert new];
        alert.messageText=@"清除历史及全部续播进度？";
        alert.informativeText=@"清除最近观看、上次的临时队列及所有列表的续播进度。保留自建列表和本地文件。";
        [alert addButtonWithTitle:@"取消"];
        [alert addButtonWithTitle:@"清除"].hasDestructiveAction=YES;
        if ([alert runModal]==NSAlertSecondButtonReturn) E(_pane,@"history-clear",nil);
    }
    else if ([tag hasPrefix:@"list-"]) {
        NSDictionary *settings=E(_pane,@"settings",nil);
        BOOL fromHistory=[tag isEqual:@"list-history"];
        BOOL recent=fromHistory || [settings[@"recentView"] boolValue];
        NSString *name=recent?@"最近观看":settings[@"listName"];
        BOOL remove=[tag isEqual:@"list-delete"], clear=fromHistory || [tag isEqual:@"list-clear"];
        if (remove || clear) {
            if (remove && (recent || ![settings[@"listId"] unsignedLongLongValue])) return;
            NSNumber *count=settings[recent?@"recentCount":@"listCount"];
            NSAlert *alert=[NSAlert new];
            alert.messageText=[NSString stringWithFormat:@"%@「%@」？",remove?@"删除":@"清空",name];
            NSString *note=recent?@"移除全部 %@ 条观看记录，保留播放进度和本地文件。之后打开的视频仍会记入最近观看。":
                (remove?@"移除这个列表和其中 %@ 个条目，保留本地文件和观看记录。":
                @"移除全部 %@ 个条目，保留列表名称和本地文件。");
            alert.informativeText=[NSString stringWithFormat:note,count];
            [alert addButtonWithTitle:@"取消"];
            [alert addButtonWithTitle:remove?@"删除列表":(recent?@"清空记录":@"清空内容")].hasDestructiveAction=YES;
            if ([alert runModal]==NSAlertSecondButtonReturn)
                E(_pane,fromHistory?@"recent-clear":(clear?@"clear":tag),recent?@"recent":[settings[@"listId"] stringValue]);
        } else {
            BOOL rename=[tag isEqual:@"list-rename"];
            NSString *title=rename?@"重命名播放列表":([tag isEqual:@"list-copy"]?@"将当前列表另存为":@"新建播放列表");
            NSString *value=[self prompt:title initial:rename?name:@""];
            if (value) E(_pane,tag,value);
        }
    }
    else if ([tag isEqual:@"save"]) {
        NSSavePanel *panel=NSSavePanel.savePanel; panel.nameFieldStringValue=@"播放列表.m3u8";
        panel.allowedContentTypes=@[[UTType typeWithFilenameExtension:@"m3u8"],[UTType typeWithFilenameExtension:@"m3u"],[UTType typeWithFilenameExtension:@"dpl"]];
        if ([panel runModal]==NSModalResponseOK) E(_pane,@"playlist-save",panel.URL.path);
    } else if ([tag isEqual:@"ontop"]) {
        _window.level=_window.level==NSFloatingWindowLevel?NSNormalWindowLevel:NSFloatingWindowLevel;
    } else if ([tag isEqual:@"colors"]||[tag isEqual:@"eq"]) [self showPanel:[tag isEqual:@"eq"]];
    else {
        NSDictionary *s=E(_pane,@"settings",nil);
        if ([tag isEqual:@"reveal"]) {
            if ([s[@"path"] isAbsolutePath]) [NSWorkspace.sharedWorkspace activateFileViewerSelectingURLs:@[[NSURL fileURLWithPath:s[@"path"]]]];
        } else if ([tag isEqual:@"folder"]) E(_pane,@"folder",json(@[s[@"path"]]));
        else if ([tag isEqual:@"captures"]) {
            [NSFileManager.defaultManager createDirectoryAtPath:s[@"capture"] withIntermediateDirectories:YES attributes:nil error:nil];
            [NSWorkspace.sharedWorkspace openURL:[NSURL fileURLWithPath:s[@"capture"]]];
        } else if ([tag isEqual:@"bind"]) {
            NSMutableArray *rows=NSMutableArray.array;
            for (NSString *k in s[@"keys"]) [rows addObject:[NSString stringWithFormat:@"%@=%@",k,s[@"keys"][k]]];
            NSString *title=[NSString stringWithFormat:@"新按键=默认按键，右边留空可删除\n例如 j=left、l=right、v=space\n%@",[rows componentsJoinedByString:@"  "]];
            NSString *binding=[self prompt:title initial:@""];
            if (binding) E(_pane,@"bind",binding);
        } else if ([tag isEqual:@"details"]||[tag isEqual:@"keys"]) {
            BOOL keys=[tag isEqual:@"keys"];
            NSAlert *info=[NSAlert new]; info.messageText=keys?@"快捷键":@"媒体属性";
            info.informativeText=keys?@"空格  播放 / 暂停        回车  全屏        Tab  信息\n← →  快退 / 快进       ↑ ↓  音量         M  静音\nD / F  前后逐帧         X / C  变速         Z  原速\nG  精确定位               P / H  书签         K  截图\n[ / ]  循环起止点        \\  取消区间循环\nS  显示字幕                . / ,  提前或延后字幕\nF5  设置      F6  列表      F7  调色      F4  停止\n⌘N  新开窗口    ⇧⌘N  新开画面\n⌘O  文件    ⌘U  网址    ⌘L  字幕    ⌘E  截图\n按住 ⌥ 拖入文件可追加到播放列表":[NSString stringWithFormat:@"%@\n\n%@",s[@"path"],s[@"details"]];
            [info runModal];
        } else {
            NSDictionary *prompts=@{@"url":@"输入网络媒体地址",@"mark":@"书签名称",@"jump":@"定位到时分秒或秒数",@"speed":@"播放速度（0.1 – 16）",@"crop":@"裁剪尺寸（宽x高+左+上），留空还原",@"interval":@"快进 / 快退秒数",@"sub-delay":@"字幕延迟（秒）",@"alang":@"首选音轨语言，逗号分隔",@"slang":@"首选字幕语言，逗号分隔"};
            if (!prompts[tag]) return;
            NSString *arg=[self prompt:prompts[tag] initial:[s[tag] description]];
            if (arg) {
                NSString *op=[@[@"alang",@"slang",@"interval"] containsObject:tag]?[@"setting:" stringByAppendingString:tag]:tag;
                if ([tag isEqual:@"crop"]) op=@"prop:video-crop";
                if ([tag isEqual:@"sub-delay"]) op=@"prop:sub-delay";
                E(_pane,op,arg);
            }
        }
    }
    E(_pane,@"post",@"refresh");
}
