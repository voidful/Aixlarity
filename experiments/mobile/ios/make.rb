require 'xcodeproj'
project=Xcodeproj::Project.new("AixQA.xcodeproj")
app=project.new_target(:application,"LaunchTests",:ios,'17.0')
test=project.new_target(:ui_test_bundle,"Composer",:ios,'17.0')
[[app,"Launch.swift"],[test,"Flow.swift"]].each do |target,swift|
  target.build_configurations.each do |cfg|
    settings=cfg.build_settings
    settings['GENERATE_INFOPLIST_FILE']='YES'
    settings['PRODUCT_BUNDLE_IDENTIFIER']="invalid.local.aixqa.#{target.name}"
    settings['TARGETED_DEVICE_FAMILY']='1'
    settings['SWIFT_VERSION']='5.0'
    settings['TEST_TARGET_NAME']='LaunchTests' if target==test
    settings['CODE_SIGNING_ALLOWED']='NO'
  end
  target.add_file_references([project.main_group.new_file(swift)])
end
test.add_dependency(app)
project.save
scheme=Xcodeproj::XCScheme.new
scheme.add_build_target(app)
scheme.set_launch_target(app)
scheme.add_test_target(test)
scheme.save_as(project.path,'QA',true)
