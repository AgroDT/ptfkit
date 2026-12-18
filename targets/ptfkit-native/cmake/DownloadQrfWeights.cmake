function(ptfkit_download_qrf_weights directory repository revision cache)
    get_filename_component(directory "${directory}" ABSOLUTE)
    file(LOCK "${directory}.lock" GUARD FUNCTION)

    set(stamp "${directory}/.revision")
    if(cache)
        set(cached_revision "")
        if(EXISTS "${stamp}")
            file(READ "${stamp}" cached_revision)
        endif()
        if(NOT cached_revision STREQUAL "${revision}\n")
            file(REMOVE_RECURSE "${directory}")
            file(MAKE_DIRECTORY "${directory}")
            # Record the revision before downloading so retries keep completed files.
            file(WRITE "${stamp}" "${revision}\n")
        endif()
    endif()

    foreach(file IN LISTS ARGN)
        set(destination "${directory}/${file}")
        if(NOT EXISTS "${destination}")
            get_filename_component(parent "${destination}" DIRECTORY)
            file(MAKE_DIRECTORY "${parent}")
            file(DOWNLOAD
                "https://huggingface.co/${repository}/resolve/${revision}/${file}"
                "${destination}.part" STATUS status TLS_VERIFY ON INACTIVITY_TIMEOUT 60
            )
            list(GET status 0 code)
            if(NOT code EQUAL 0)
                file(REMOVE "${destination}.part")
                list(GET status 1 detail)
                message(FATAL_ERROR "Could not download QRF weights ${repository}@${revision}/${file}: ${detail}")
            endif()
            file(RENAME "${destination}.part" "${destination}")
        endif()
    endforeach()
endfunction()

if(CMAKE_SCRIPT_MODE_FILE STREQUAL CMAKE_CURRENT_LIST_FILE)
    cmake_minimum_required(VERSION 3.21)
    if(NOT PTFKIT_QRF_MANIFEST OR NOT PTFKIT_QRF_DESTINATION)
        message(FATAL_ERROR "Set PTFKIT_QRF_MANIFEST and PTFKIT_QRF_DESTINATION")
    endif()

    include("${PTFKIT_QRF_MANIFEST}")
    ptfkit_download_qrf_weights(
        "${PTFKIT_QRF_DESTINATION}" "${PTFKIT_QRF_REPO}" "${PTFKIT_QRF_REVISION}"
        "${PTFKIT_QRF_CACHE}" ${PTFKIT_QRF_FILES}
    )
endif()
